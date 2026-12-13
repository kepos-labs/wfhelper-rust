#requires -Version 7.0
# Comparative only. The existing test-reward-matrix.ps1 remains the strict gate.
param(
    [Parameter(Mandatory)][string]$Catalog,
    [Parameter(Mandatory)][string]$Labels,
    [Parameter(Mandatory)][string]$OutDir,
    [ValidateSet('Stress','Holdout')][string]$Mode = 'Stress'
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$root = [IO.Directory]::CreateDirectory($OutDir).FullName
$work = (New-Item -ItemType Directory -Path (Join-Path $root ([guid]::NewGuid().ToString('N')))).FullName
& "$PSScriptRoot/make-reward-matrix.ps1" -Labels $Labels -OutDir $work -Mode $Mode
$source = (Resolve-Path -LiteralPath $Catalog).Path
$previous = @{}
foreach ($key in 'WFHELPER_REPLAY_REWARD_CATALOG','WFHELPER_REPLAY_REWARD_MANIFEST','WFHELPER_OCR_TRIAL') {
    $previous[$key] = [Environment]::GetEnvironmentVariable($key)
}
Push-Location (Join-Path $PSScriptRoot '../../tauri-desktop')
try {
    $env:WFHELPER_REPLAY_REWARD_CATALOG = $source
    $env:WFHELPER_REPLAY_REWARD_MANIFEST = Join-Path $work 'manifest.json'
    $results = foreach ($method in 'baseline','sauvola','local','otsu','crop') {
        $env:WFHELPER_OCR_TRIAL = $method
        $log = Join-Path $work "$method.log"
        & cargo test --locked --manifest-path src-tauri/Cargo.toml --features custom-protocol -- --ignored --nocapture --test-threads=1 measures_live_reward_corpus *> $log
        $code = $LASTEXITCODE
        $text = Get-Content $log -Raw
        # The strict replay intentionally fails on unknown cards from degraded inputs.
        if ($code -ne 0 -and ($code -ne 101 -or $text -notmatch 'live OCR corpus contains regressions')) {
            throw "Replay failed: $log"
        }
        if ($text -notmatch 'OCR replay ms: p50=(\d+) p95=(\d+)') { throw "Missing timings: $log" }
        $p50,$p95 = [int]$Matches[1],[int]$Matches[2]
        $pattern = 'Exact cards (\d+)/96; exact screens (\d+)/24; unknown (\d+); wrong columns or IDs (\d+); false positives (\d+)'
        $match = [regex]::Match($text,$pattern)
        if (!$match.Success) {
            throw "Incomplete replay: $log"
        }
        $hits = foreach ($line in ($text -split "\n")) {
            if ($line -match 'selected \[(.*)\]') {
                $slots = @([regex]::Matches($Matches[1], 'Some\("[^"]+"\)|None'))
                if ($slots.Count -notin 0,4) { throw "Unexpected layout: $log" }
                foreach ($i in 0..3) { $i -lt $slots.Count -and $slots[$i].Value.StartsWith('Some') }
            }
        }
        if ($hits.Count -ne 96) { throw "Incomplete card mapping: $log" }
        if ($method -eq 'baseline') { $reference = $hits }
        $lost = @(0..95 | Where-Object { $reference[$_] -and !$hits[$_] }).Count
        $summary = $match.Groups
        [pscustomobject]@{
            Method=$method; Cards=[int]$summary[1].Value; Screens=[int]$summary[2].Value
            Unknown=[int]$summary[3].Value; Wrong=[int]$summary[4].Value; FalsePositive=[int]$summary[5].Value
            Lost=$lost; P50ms=$p50; P95ms=$p95
        }
    }
    $results | Export-Csv (Join-Path $work 'results.csv') -NoTypeInformation
    $results | Format-Table
    if ($results | Where-Object { $_.Wrong -or $_.FalsePositive -or ($_.Method -eq 'crop' -and $_.Lost) }) {
        throw 'Incorrect identification or lost card. Inspect the individual logs.'
    }
} finally {
    Pop-Location
    foreach ($key in $previous.Keys) { [Environment]::SetEnvironmentVariable($key,$previous[$key]) }
    Write-Output "Results: $work"
}
