<#
.SYNOPSIS
Summarizes disk-write-logger CSV logs: who wrote how many GB in the last N hours.

.DESCRIPTION
Reads proc-*.csv, disk-*.csv and procs-*.csv from -LogDir and prints:
  * total physical disk writes vs process-attributed writes for the window
  * top processes by GB and extrapolated GB/day
  * top individual PIDs with command lines
  * hourly totals with the top writer of each hour

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File .\disk-write-report.ps1 -Hours 24

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File .\disk-write-report.ps1 -Hours 2 -Top 10
#>
[CmdletBinding()]
param(
    [ValidateRange(0.1, 8760)][double]$Hours = 24,
    [int]$Top = 15,
    [string]$LogDir = (Join-Path $env:LOCALAPPDATA 'ssd-write-logger\logs')
)

$ErrorActionPreference = 'Stop'

if (-not (Test-Path -LiteralPath $LogDir)) {
    Write-Host "No log directory at $LogDir. Start disk-write-logger.ps1 first."
    return
}

$nowUtc = (Get-Date).ToUniversalTime()
$since = $nowUtc.AddHours(-$Hours).ToString('yyyy-MM-dd HH:mm:ss')

function Format-Duration {
    param([double]$Hours)
    if ($Hours -lt (1 / 60)) { return ('{0:N0} s' -f ($Hours * 3600)) }
    if ($Hours -lt 1) { return ('{0:N0} min' -f ($Hours * 60)) }
    return ('{0:N1} h' -f $Hours)
}

function Get-LogFiles {
    param([string]$Pattern)
    Get-ChildItem -LiteralPath $LogDir -Filter $Pattern -File -ErrorAction SilentlyContinue |
        Where-Object { $_.LastWriteTimeUtc -ge $nowUtc.AddHours(-$Hours - 2) }
}

$procFiles = Get-LogFiles 'proc-*.csv'
if (-not $procFiles) {
    Write-Host "No proc-*.csv files newer than $Hours h in $LogDir."
    return
}

$rows = New-Object System.Collections.Generic.List[object]
foreach ($file in $procFiles) {
    Import-Csv -LiteralPath $file.FullName | ForEach-Object {
        if ($_.ts_utc -ge $since) { $rows.Add($_) }
    }
}
if ($rows.Count -eq 0) {
    Write-Host "No samples in the last $Hours h."
    return
}

$procTotal = [double]($rows | Measure-Object -Property bytes_window -Sum).Sum

$diskFiles = Get-LogFiles 'disk-*.csv'
$diskRows = New-Object System.Collections.Generic.List[object]
foreach ($file in $diskFiles) {
    Import-Csv -LiteralPath $file.FullName | ForEach-Object {
        if ($_.ts_utc -ge $since) { $diskRows.Add($_) }
    }
}

# Coverage must come from the sampling clock, not from the process rows: proc-*.csv only gets a
# row for ticks where something wrote, so an idle machine would inflate the GB/day extrapolation.
# disk-*.csv has one row per tick, so prefer it. Add one sample interval because each row's bytes
# describe the window that ended at its timestamp.
$spanRows = if ($diskRows.Count -gt 0) { $diskRows } else { $rows }
$ticks = @($spanRows | ForEach-Object { [datetime]::ParseExact($_.ts_utc, 'yyyy-MM-dd HH:mm:ss', $null) })
$firstTick = ($ticks | Measure-Object -Minimum).Minimum
$lastTick = ($ticks | Measure-Object -Maximum).Maximum
$intervals = @($spanRows | ForEach-Object { [double]$_.interval_sec } | Where-Object { $_ -gt 0 })
$sampleHours = if ($intervals.Count -gt 0) { ($intervals | Measure-Object -Average).Average / 3600 } else { 0 }
$coveredHours = [math]::Max(($lastTick - $firstTick).TotalHours + $sampleHours, 0)
$canScale = $coveredHours -ge 0.5
$scale = if ($canScale) { 24 / $coveredHours } else { 0 }
$spanText = Format-Duration $coveredHours

Write-Host ''
Write-Host ("=== PROCESS WRITES, last {0} h ({1:yyyy-MM-dd HH:mm} to {2:yyyy-MM-dd HH:mm} local) ===" -f $Hours, $firstTick.ToLocalTime(), $lastTick.ToLocalTime())
if ($canScale) {
    Write-Host ("Process-attributed: {0} GB  ({1:N1} GB/day)" -f [math]::Round($procTotal / 1GB, 2), [math]::Round($procTotal * $scale / 1GB, 1))
} else {
    Write-Host ("Process-attributed: {0} GB  (covered {1}, too short to extrapolate)" -f [math]::Round($procTotal / 1GB, 2), $spanText)
}

if ($diskRows.Count -gt 0) {
    $diskTotal = [double]($diskRows | Measure-Object -Property disk_bytes_window -Sum).Sum
    $procInDisk = [double]($diskRows | Measure-Object -Property proc_bytes_window -Sum).Sum
    if ($canScale) {
        Write-Host ("Physical disk:    {0} GB  ({1:N1} GB/day)   unattributed: {2} GB" -f `
            [math]::Round($diskTotal / 1GB, 2), [math]::Round($diskTotal * $scale / 1GB, 1),
            [math]::Round(($diskTotal - $procInDisk) / 1GB, 2))
    } else {
        Write-Host ("Physical disk:    {0} GB  (covered {1})   unattributed: {2} GB" -f `
            [math]::Round($diskTotal / 1GB, 2), $spanText,
            [math]::Round(($diskTotal - $procInDisk) / 1GB, 2))
    }
    Write-Host '  (physical includes cache flushes, NTFS journal/metadata and write amplification)'
}
Write-Host ''

$byName = $rows | Group-Object -Property name | ForEach-Object {
    $sum = [double]($_.Group | Measure-Object -Property bytes_window -Sum).Sum
    [pscustomobject]@{
        Process = $_.Name
        GB      = [math]::Round($sum / 1GB, 2)
        GBday   = if ($canScale) { [math]::Round($sum * $scale / 1GB, 1) } else { $null }
        Pct     = if ($procTotal -gt 0) { [math]::Round(100 * $sum / $procTotal, 1) } else { 0 }
        Samples = $_.Count
    }
} | Sort-Object GB -Descending | Select-Object -First $Top

Write-Host "=== TOP PROCESSES ==="
$byName | Format-Table Process, GB, GBday, Pct, Samples -AutoSize | Out-String -Width 200 | Write-Host

$cmdMap = @{}
foreach ($file in (Get-LogFiles 'procs-*.csv')) {
    Import-Csv -LiteralPath $file.FullName | ForEach-Object {
        $cmdMap[$_.pid + '|' + $_.start] = $_.cmdline
    }
}

$byPid = $rows | Group-Object -Property @{ Expression = { $_.pid + '|' + $_.start } } | ForEach-Object {
    $sum = [double]($_.Group | Measure-Object -Property bytes_window -Sum).Sum
    $first = $_.Group[0]
    $cmd = [string]$cmdMap[$_.Name]
    if ($cmd.Length -gt 140) { $cmd = $cmd.Substring(0, 140) + '...' }
    [pscustomobject]@{
        PID     = [int]$first.pid
        Process = $first.name
        GB      = [math]::Round($sum / 1GB, 2)
        GBday   = if ($canScale) { [math]::Round($sum * $scale / 1GB, 1) } else { $null }
        Command = $cmd
    }
} | Sort-Object GB -Descending | Select-Object -First $Top

Write-Host "=== TOP PIDs (with command line) ==="
$byPid | Format-Table PID, Process, GB, GBday, Command -AutoSize | Out-String -Width 260 | Write-Host

$hourly = $rows | Group-Object -Property @{ Expression = { $_.ts_local.Substring(0, 13) } } | Sort-Object Name | ForEach-Object {
    $sum = [double]($_.Group | Measure-Object -Property bytes_window -Sum).Sum
    $topName = ($_.Group | Group-Object name | ForEach-Object {
        [pscustomobject]@{ Name = $_.Name; Bytes = [double]($_.Group | Measure-Object bytes_window -Sum).Sum }
    } | Sort-Object Bytes -Descending | Select-Object -First 1)
    [pscustomobject]@{
        Hour    = $_.Name
        GB      = [math]::Round($sum / 1GB, 2)
        TopProc = if ($topName) { '{0} ({1} GB)' -f $topName.Name, [math]::Round($topName.Bytes / 1GB, 2) } else { '' }
    }
} | Select-Object -Last 24

Write-Host "=== PER HOUR (last 24 h in window) ==="
$hourly | Format-Table Hour, GB, TopProc -AutoSize | Out-String -Width 200 | Write-Host
