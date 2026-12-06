param(
    [Parameter(Mandatory = $true)][string]$ApplicationId,
    [switch]$Cycle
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
    if (!$matched) { Start-Sleep -Milliseconds 500 }
} until ($matched -or [DateTime]::UtcNow -ge $deadline)

$claims = @(if (Test-Path -LiteralPath $ledger) {
    (Get-Content -LiteralPath $ledger -Raw | ConvertFrom-Json) | Where-Object id -eq $claimId
})
if ($matched -ne 1 -or $claims.Count -ne 1) {
    throw "World reminder $claimId matched in Windows history: $matched. Persisted claims: $($claims.Count)."
}
Write-Output "Installed WFHelper Rust delivered $claimId to Windows notification history."
