param(
    [Parameter(Mandatory = $true)][string]$Executable,
    [Parameter(Mandatory = $true)][string]$ApplicationId
)

$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_OS -ne 'Windows' -or !$env:RUNNER_TEMP) {
    throw 'This notification test requires an isolated GitHub Actions runner profile.'
}

$null = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
$history = [Windows.UI.Notifications.ToastNotificationManager]::History
$marker = 'WFHelper notification smoke ' + [Guid]::NewGuid().ToString('N')
$roaming = [Environment]::GetFolderPath('ApplicationData')
$config = Join-Path $roaming $ApplicationId
$reminders = Join-Path $config 'arbitration-reminders.json'
$lock = Join-Path $config 'arbitration-reminders.lock'
$configExisted = Test-Path -LiteralPath $config
$lockExisted = Test-Path -LiteralPath $lock
$remindersExisted = Test-Path -LiteralPath $reminders
$original = if ($remindersExisted) { ,([IO.File]::ReadAllBytes($reminders)) }
$process = $null
$start = [DateTimeOffset]::UtcNow.AddMinutes(3).ToUnixTimeMilliseconds()
$key = "${start}:SolNode1"

try {
    New-Item -ItemType Directory -Force -Path $config | Out-Null
    $fixture = @{ rows = @(@{ key = $key; start = $start; node = $marker; sent = $false }) }
    [IO.File]::WriteAllText($reminders, ($fixture | ConvertTo-Json -Depth 4 -Compress))
    $process = Start-Process -FilePath $Executable -PassThru
    $deadline = [DateTime]::UtcNow.AddSeconds(35)
    $found = $false
    while ([DateTime]::UtcNow -lt $deadline) {
        $process.Refresh()
        if ($process.HasExited) { throw "WFHelper Rust exited before sending the reminder. Exit: $($process.ExitCode)" }
        foreach ($toast in $history.GetHistory($ApplicationId)) {
            $xml = $toast.Content.GetXml()
            # Match the unique marker and the expected title in the same notification.
            if ($xml.Contains($marker) -and $xml.Contains("Arbitrage $([char]0x00e0) venir")) {
                $found = $true
                break
            }
        }
        if ($found) { break }
        Start-Sleep -Milliseconds 500
    }

    $record = Get-Content -LiteralPath $reminders -Raw | ConvertFrom-Json
    $claim = $record.delivered -and $record.delivered.PSObject.Properties[$key]
    if (!$found) {
        throw "The Windows notification history did not contain the unique Arbitration reminder. Worker claimed occurrence: $([bool]$claim)."
    }
    if (!$claim) { throw 'Windows received the reminder, but the worker did not persist the occurrence claim.' }
    Write-Output 'The installed WFHelper Rust delivered the Arbitration reminder to Windows notification history.'
} finally {
    if ($process) {
        $process.Refresh()
        if (!$process.HasExited -and (!$process.CloseMainWindow() -or !$process.WaitForExit(5000))) {
            Stop-Process -Id $process.Id -ErrorAction SilentlyContinue
            $process.WaitForExit()
        }
    }
    if ($remindersExisted) {
        [IO.File]::WriteAllBytes($reminders, [byte[]]$original)
    } else {
        Remove-Item -LiteralPath $reminders -ErrorAction SilentlyContinue
    }
    if (!$lockExisted) { Remove-Item -LiteralPath $lock -ErrorAction SilentlyContinue }
    if (!$configExisted -and (Test-Path -LiteralPath $config) -and !(Get-ChildItem -LiteralPath $config -Force)) {
        Remove-Item -LiteralPath $config
    }
}
