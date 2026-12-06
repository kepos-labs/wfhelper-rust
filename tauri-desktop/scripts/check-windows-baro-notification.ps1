param(
    [Parameter(Mandatory = $true)][string]$ApplicationId,
    [switch]$Cycle,
    [ValidateSet('Arrival', 'Varzia')][string]$Vendor,
    [switch]$Absent
)

$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or
    $env:RUNNER_OS -ne 'Windows' -or !$env:WFHELPER_SMOKE_BARO_MARKER) {
    throw 'This notification test requires an isolated GitHub-hosted Windows runner.'
}

$null = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
$history = [Windows.UI.Notifications.ToastNotificationManager]::History
$title = if ($Cycle) { 'Cetus' } else { "D$([char]0x00e9)part de Baro Ki$([char]0x2019)Teer" }
$body = if ($Cycle) { 'Nouvelle phase' } else { $env:WFHELPER_SMOKE_BARO_MARKER }
$claimId = if ($Cycle) { 'cycle-start:Cetus' } else { 'baro:departure' }
switch ($Vendor) {
    'Arrival' {
        $title = "Arriv$([char]0x00e9)e de Baro Ki$([char]0x2019)Teer"
        $body = $env:WFHELPER_SMOKE_BARO_MARKER + '-arrival'
        $claimId = 'baro:arrival'
    }
    'Varzia' {
        $title = "Nouvelle rotation de la R$([char]0x00e9)surgence Prime"
        $body = $env:WFHELPER_SMOKE_BARO_MARKER + '-varzia'
        $claimId = 'varzia:rotation'
    }
}
$ledger = Join-Path ([Environment]::GetFolderPath('ApplicationData')) "$ApplicationId/world-expirations.json"
$deadline = [DateTime]::UtcNow.AddSeconds(35)
do {
    $matched = 0
    foreach ($toast in $history.GetHistory($ApplicationId)) {
        $xml = $toast.Content.GetXml()
        if ($xml.Contains($title) -and $xml.Contains($body) -and (!$Cycle -or $xml.Contains('Nuit'))) {
            $matched++
        }
    }
    if (!$matched -and !$Absent) { Start-Sleep -Milliseconds 500 }
} until ($Absent -or $matched -or [DateTime]::UtcNow -ge $deadline)

$claims = @(if (Test-Path -LiteralPath $ledger) {
    (Get-Content -LiteralPath $ledger -Raw | ConvertFrom-Json) | Where-Object id -eq $claimId
})
$expected = if ($Absent) { 0 } else { 1 }
if ($matched -ne $expected -or $claims.Count -ne $expected) {
    throw "World reminder $claimId matched in Windows history: $matched. Persisted claims: $($claims.Count)."
}
if (!$Absent) {
    Write-Output "Installed WFHelper Rust delivered $claimId to Windows notification history."
}
