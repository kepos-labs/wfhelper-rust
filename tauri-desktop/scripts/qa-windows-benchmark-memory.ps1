param([Parameter(Mandatory=$true)][int]$RootProcessId)

$ErrorActionPreference = 'Stop'
$tree = [System.Collections.Generic.HashSet[int]]::new()
$rows = @(Get-CimInstance Win32_PerfFormattedData_PerfProc_Process)
$root = @($rows | Where-Object IDProcess -eq $RootProcessId)
if ($root.Count -ne 1) { throw 'Benchmark root process is unavailable.' }
$null = $tree.Add($RootProcessId)
do {
    $previousCount = $tree.Count
    foreach ($row in $rows) {
        if ($row.IDProcess -gt 0 -and $tree.Contains([int]$row.CreatingProcessID)) {
            $null = $tree.Add([int]$row.IDProcess)
        }
    }
} while ($tree.Count -gt $previousCount)
$ownedRows = @($rows | Where-Object { $tree.Contains([int]$_.IDProcess) })
[pscustomobject]@{
    processes = $ownedRows.Count
    private = ($ownedRows | Measure-Object PrivateBytes -Sum).Sum
    resident = ($ownedRows | Measure-Object WorkingSet -Sum).Sum
    residentPrivate = ($ownedRows | Measure-Object WorkingSetPrivate -Sum).Sum
} | ConvertTo-Json -Compress
