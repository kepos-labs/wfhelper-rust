param([Parameter(Mandatory = $true)][string]$ApplicationId)

$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or
    $env:RUNNER_OS -ne 'Windows' -or !$env:WFHELPER_SMOKE_BARO_MARKER) {
    throw 'This notification test requires an isolated GitHub-hosted Windows runner.'
}

$null = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
$history = [Windows.UI.Notifications.ToastNotificationManager]::History
$title = "D$([char]0x00e9)part de Baro Ki$([char]0x2019)Teer"
$ledger = Join-Path ([Environment]::GetFolderPath('ApplicationData')) "$ApplicationId/world-expirations.json"
$deadline = [DateTime]::UtcNow.AddSeconds(35)
$found = $false
do {
    foreach ($toast in $history.GetHistory($ApplicationId)) {
        $xml = $toast.Content.GetXml()
        if ($xml.Contains($title) -and $xml.Contains($env:WFHELPER_SMOKE_BARO_MARKER)) {
            $found = $true
            break
        }
    }
    if (!$found) { Start-Sleep -Milliseconds 500 }
} until ($found -or [DateTime]::UtcNow -ge $deadline)

$claims = @(if (Test-Path -LiteralPath $ledger) {
    (Get-Content -LiteralPath $ledger -Raw | ConvertFrom-Json) | Where-Object id -eq 'baro:departure'
})
if (!$found -or $claims.Count -ne 1) {
    throw "Baro reminder: found in Windows history: $found. Persisted departure claims: $($claims.Count)."
}
Write-Output 'Installed WFHelper Rust delivered the Baro reminder to Windows notification history.'
