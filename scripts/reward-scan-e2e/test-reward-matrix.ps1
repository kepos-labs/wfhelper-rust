#requires -Version 7.0
# Windows OCR, local public catalog snapshot and the usual Tauri build prerequisites.
param(
    [Parameter(Mandatory)][string]$Catalog,
    [Parameter(Mandatory)][string]$OutDir,
    [string[]]$Replay = @()
)
$ErrorActionPreference = 'Stop'
$root = [IO.Directory]::CreateDirectory($OutDir).FullName
$work = New-Item -ItemType Directory -Path (Join-Path $root ([guid]::NewGuid().ToString('N')))
$extra = @($Replay | ForEach-Object { (Resolve-Path -LiteralPath $_).Path })
$source = (Resolve-Path -LiteralPath $Catalog).Path
$vars = @('WFHELPER_REPLAY_REWARD_CATALOG','WFHELPER_OCR_LABELS','WFHELPER_REPLAY_REWARD_MANIFEST')
$previous = @{}
foreach ($name in $vars) { $previous[$name] = [Environment]::GetEnvironmentVariable($name) }

function Invoke-RewardTest([string]$LogName, [string[]]$Tests) {
    $log = Join-Path $work.FullName "$LogName.log"
    & cargo test --locked --manifest-path src-tauri/Cargo.toml --features custom-protocol -- --ignored --nocapture --test-threads=1 @Tests *> $log
    $code = $LASTEXITCODE
    Select-String -Path $log -Pattern 'OCR labels:|Exact cards|Targeted OCR retries:|test result:' | ForEach-Object Line
    if ($code -ne 0 -or !(Select-String -Path $log -Pattern "test result: ok\. $($Tests.Count) passed;" -Quiet)) {
        throw "OCR failed or tests missing. See $log"
    }
}

Push-Location (Join-Path $PSScriptRoot '../../tauri-desktop')
try {
    $env:WFHELPER_REPLAY_REWARD_CATALOG = $source
    $env:WFHELPER_OCR_LABELS = Join-Path $work.FullName 'labels.json'
    Invoke-RewardTest 'labels' @('export_ocr_labels')
    Invoke-RewardTest 'controls' @('blank_frame_has','reads_synthetic','replays_public_electron')
    $failed = @()
    foreach ($mode in 'Matrix','Catalog') {
        $path = Join-Path $work.FullName $mode
        & "$PSScriptRoot/make-reward-matrix.ps1" -Labels $env:WFHELPER_OCR_LABELS -OutDir $path -Mode $mode
        $env:WFHELPER_REPLAY_REWARD_MANIFEST = Join-Path $path 'manifest.json'
        try { Invoke-RewardTest $mode @('measures_live_reward_corpus') } catch { $failed += $_.Exception.Message }
    }
    for ($i=0; $i -lt $extra.Count; $i++) {
        $env:WFHELPER_REPLAY_REWARD_MANIFEST = $extra[$i]
        try { Invoke-RewardTest "replay-$i" @('measures_live_reward_corpus') } catch { $failed += $_.Exception.Message }
    }
    if ($failed.Count) { throw ($failed -join [Environment]::NewLine) }
} finally {
    Pop-Location
    foreach ($name in $vars) { [Environment]::SetEnvironmentVariable($name, $previous[$name]) }
    Write-Output "Results: $($work.FullName)"
}
