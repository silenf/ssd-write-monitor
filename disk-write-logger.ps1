<#
.SYNOPSIS
Logs per-process disk write volume and total physical disk writes to CSV.

.DESCRIPTION
Every -IntervalSec seconds this samples Win32_Process.WriteTransferCount (cumulative bytes
written by each process) and the physical disk write counter, computes the delta, and appends
rows to daily CSV files in -OutDir:

  proc-YYYY-MM-DD.csv   ts_utc,ts_local,interval_sec,pid,name,start,bytes_window,lifetime_bytes
  disk-YYYY-MM-DD.csv   ts_utc,ts_local,interval_sec,disk_bytes_window,disk_bytes_per_sec,proc_bytes_window,unattributed_bytes
  procs-YYYY-MM-DD.csv  ts_utc,pid,name,start,cmdline   (one row per process seen, for identification)
  sessions.jsonl        one line per logger start
  diagnostics.log       ts_utc,kind,detail   (why a disk row is missing: counter failures,
                        counter resets, or a missing '_Total' instance)

Notes
  * WriteTransferCount includes writes to files, pipes and devices, and counts buffered writes
    when issued. The disk-*.csv rows are the ground truth from the physical disk counter, so the
    gap between the two includes cache flushing, NTFS journal/metadata and write amplification.
  * No admin required. svchost rows are tagged with their hosted services automatically.
    Admin is only needed to inspect Defender exclusions or the Windows Search index.
  * Logs go to %LOCALAPPDATA%\ssd-write-logger\logs by default, deliberately outside OneDrive.

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File .\disk-write-logger.ps1 -IntervalSec 10

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File .\disk-write-logger.ps1 -IntervalSec 5 -Ticks 3
#>
[CmdletBinding()]
param(
    [ValidateRange(1, 3600)][int]$IntervalSec = 10,
    [string]$OutDir = (Join-Path $env:LOCALAPPDATA 'ssd-write-logger\logs'),
    [int]$Ticks = 0,
    [switch]$Quiet
)

$ErrorActionPreference = 'Stop'

$instanceMutex = New-Object System.Threading.Mutex($false, 'SsdWriteLogger')
if (-not $instanceMutex.WaitOne(0)) {
    Write-Error 'Another disk-write-logger instance is already running in this session.'
    exit 1
}

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

function ConvertTo-CsvField {
    param([string]$Value)
    if ([string]::IsNullOrEmpty($Value)) { return '' }
    if ($Value -match '[",\r\n]') { return '"' + ($Value -replace '"', '""') + '"' }
    return $Value
}

function Add-ContentWithRetry {
    param(
        [string]$LiteralPath,
        [string]$Value,
        [int]$MaxAttempts = 5,
        [int]$DelayMs = 50
    )
    for ($attempt = 1; $attempt -le $MaxAttempts; $attempt++) {
        try {
            Add-Content -LiteralPath $LiteralPath -Encoding ASCII -Value $Value -ErrorAction Stop
            return
        } catch {
            if ($attempt -eq $MaxAttempts) { throw }
            Start-Sleep -Milliseconds ($DelayMs * $attempt)
        }
    }
}

$diagFile = Join-Path $OutDir 'diagnostics.log'
if (-not (Test-Path -LiteralPath $diagFile)) {
    Add-ContentWithRetry -LiteralPath $diagFile -Value 'ts_utc,kind,detail'
}

# Gaps in disk-*.csv used to be silent. Anything that keeps a disk row from being written is
# recorded here, so a missing row can always be explained after the fact.
function Add-Diagnostic {
    param([string]$Kind, [string]$Detail)
    $line = (Get-Date).ToUniversalTime().ToString('yyyy-MM-dd HH:mm:ss') + ',' +
        $Kind + ',' + (ConvertTo-CsvField $Detail)
    try { Add-ContentWithRetry -LiteralPath $diagFile -Value $line } catch { }
}

function Get-DiskSnapshot {
    $script:diskSnapshotError = $null
    $script:diskSnapshotNote = $null
    try {
        $disks = @(Get-CimInstance -ClassName Win32_PerfRawData_PerfDisk_PhysicalDisk -ErrorAction Stop)
    } catch {
        $script:diskSnapshotError = $_.Exception.Message
        return $null
    }
    if ($disks.Count -eq 0) {
        $script:diskSnapshotError = 'no PhysicalDisk instances returned'
        return $null
    }
    $total = $disks | Where-Object { $_.Name -eq '_Total' } | Select-Object -First 1
    if ($null -ne $total) { return $total }
    # Defensive: '_Total' is normally not localized, but never lose the counter layer silently.
    $script:diskSnapshotNote = "no '_Total' instance, using the largest counter. Instances: " +
        ($disks.Name -join ', ')
    $disks | Sort-Object -Property DiskWriteBytesPersec -Descending | Select-Object -First 1
}

$serviceMap = @{}
$serviceMapAt = $null

function Update-ServiceMap {
    try {
        $map = @{}
        foreach ($svc in Get-CimInstance -ClassName Win32_Service -Property Name, ProcessId -ErrorAction Stop) {
            $svcPid = [int]$svc.ProcessId
            if ($svcPid -le 0) { continue }
            if ($map.ContainsKey($svcPid)) { $map[$svcPid] = $map[$svcPid] + ',' + $svc.Name }
            else { $map[$svcPid] = $svc.Name }
        }
        $script:serviceMap = $map
        $script:serviceMapAt = Get-Date
    } catch { }
}

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)

$known = @{}
$seen = @{}
$prevDisk = $null
$prevTick = $null
$tickIndex = 0
$startedAt = Get-Date
$diskGapStreak = 0
$diskAnomalyNotified = $false
$diskTotalFallbackNoted = $false

$meta = [pscustomobject]@{
    started_local = $startedAt.ToString('yyyy-MM-dd HH:mm:ss')
    computer      = $env:COMPUTERNAME
    user          = "$env:USERDOMAIN\$env:USERNAME"
    interval_sec  = $IntervalSec
    elevated      = $isAdmin
    out_dir       = $OutDir
}
$meta | ConvertTo-Json -Compress | Add-Content -LiteralPath (Join-Path $OutDir 'sessions.jsonl') -Encoding ASCII

# The first WMI call after boot can take a minute while providers load. Prime them so the
# first logged interval is not inflated by that one-time cost.
$warmupStart = Get-Date
[void](Get-CimInstance -ClassName Win32_Process -Property ProcessId, Name, CreationDate, WriteTransferCount, CommandLine -ErrorAction SilentlyContinue |
    Select-Object -First 1)
[void](Get-CimInstance -ClassName Win32_PerfRawData_PerfDisk_PhysicalDisk -ErrorAction SilentlyContinue)
$warmupSeconds = ((Get-Date) - $warmupStart).TotalSeconds

if (-not $Quiet) {
    Write-Host ("Warmed up in {0:N1}s. Logging to {1} every {2}s. Ctrl+C to stop." -f $warmupSeconds, $OutDir, $IntervalSec)
}

try {
    while ($true) {
        $tickIndex++
        $tickStart = Get-Date
        try {
            $utc = $tickStart.ToUniversalTime()
            $utcStr = $utc.ToString('yyyy-MM-dd HH:mm:ss')
            $localStr = $tickStart.ToString('yyyy-MM-dd HH:mm:ss')

            $snap = Get-CimInstance -ClassName Win32_Process -Property ProcessId, Name, CreationDate, WriteTransferCount, CommandLine
            $disk = Get-DiskSnapshot
            if ($null -eq $disk) {
                $diskGapStreak++
                if ($diskGapStreak -eq 1) {
                    $gapMsg = 'disk counter unavailable: ' + $script:diskSnapshotError +
                        ' (this interval has no disk-*.csv row)'
                    if (-not $Quiet) { Write-Warning $gapMsg }
                    Add-Diagnostic 'disk_snapshot_failed' $gapMsg
                }
            } else {
                if ($null -ne $script:diskSnapshotNote -and -not $diskTotalFallbackNoted) {
                    $diskTotalFallbackNoted = $true
                    if (-not $Quiet) { Write-Warning $script:diskSnapshotNote }
                    Add-Diagnostic 'disk_total_fallback' $script:diskSnapshotNote
                }
                if ($diskGapStreak -gt 0) {
                    Add-Diagnostic 'disk_snapshot_recovered' ("after {0} failed interval(s)" -f $diskGapStreak)
                    $diskGapStreak = 0
                }
            }

            $interval = 0.0
            if ($null -ne $prevTick) { $interval = ($tickStart - $prevTick).TotalSeconds }
            $prevTick = $tickStart

            $day = $tickStart.ToString('yyyy-MM-dd')
            $procFile = Join-Path $OutDir "proc-$day.csv"
            $diskFile = Join-Path $OutDir "disk-$day.csv"
            $cmdFile = Join-Path $OutDir "procs-$day.csv"

            if (-not (Test-Path -LiteralPath $procFile)) {
                Add-ContentWithRetry -LiteralPath $procFile -Value 'ts_utc,ts_local,interval_sec,pid,name,start,bytes_window,lifetime_bytes'
            }
            if (-not (Test-Path -LiteralPath $diskFile)) {
                Add-ContentWithRetry -LiteralPath $diskFile -Value 'ts_utc,ts_local,interval_sec,disk_bytes_window,disk_bytes_per_sec,proc_bytes_window,unattributed_bytes'
            }
            if (-not (Test-Path -LiteralPath $cmdFile)) {
                Add-ContentWithRetry -LiteralPath $cmdFile -Value 'ts_utc,pid,name,start,cmdline'
            }

            $procRows = New-Object System.Collections.Generic.List[string]
            $cmdRows = New-Object System.Collections.Generic.List[string]
            $alive = @{}
            $procSum = [uint64]0
            $top = @{}

            if ($null -eq $serviceMapAt -or ((Get-Date) - $serviceMapAt).TotalSeconds -gt 120) {
                Update-ServiceMap
            }

            foreach ($p in $snap) {
                if ($null -eq $p -or $null -eq $p.ProcessId) { continue }
                $procId = [int]$p.ProcessId
                $procName = if ([string]::IsNullOrEmpty($p.Name)) { 'unknown' } else { [string]$p.Name }
                $startStr = if ($p.CreationDate) { $p.CreationDate.ToString('o') } else { '0' }
                $key = "$procId|$startStr"
                $alive[$key] = $true

                $count = if ($null -ne $p.WriteTransferCount) { [uint64]$p.WriteTransferCount } else { [uint64]0 }
                $delta = [uint64]0
                if ($known.ContainsKey($key)) {
                    $previous = $known[$key]
                    if ($count -ge $previous) { $delta = $count - $previous }
                }
                $known[$key] = $count

                if (-not $seen.ContainsKey($key)) {
                    $seen[$key] = $true
                    $cmd = if ($null -ne $p.CommandLine) { [string]$p.CommandLine } else { '' }
                    if ($procName -eq 'svchost.exe') {
                        $svcNames = $serviceMap[$procId]
                        if ($svcNames) { $cmd = (($cmd + ' [services: ' + $svcNames + ']').Trim()) }
                    }
                    $cmdRows.Add(($utcStr + ',' + $procId + ',' + (ConvertTo-CsvField $procName) + ',' +
                        (ConvertTo-CsvField $startStr) + ',' + (ConvertTo-CsvField $cmd)))
                }

                if ($delta -gt 0) {
                    $procSum += $delta
                    $procRows.Add(($utcStr + ',' + $localStr + ',' + [math]::Round($interval, 2) + ',' +
                        $procId + ',' + (ConvertTo-CsvField $procName) + ',' + (ConvertTo-CsvField $startStr) + ',' +
                        $delta + ',' + $count))
                    $top[$procName] = [uint64]($top[$procName] + $delta)
                }
            }

            foreach ($key in @($known.Keys)) {
                if (-not $alive.ContainsKey($key)) {
                    $known.Remove($key)
                    if ($seen.ContainsKey($key)) { $seen.Remove($key) }
                }
            }

            if ($procRows.Count -gt 0) {
                Add-ContentWithRetry -LiteralPath $procFile -Value ($procRows -join "`r`n")
            }
            if ($cmdRows.Count -gt 0) {
                Add-ContentWithRetry -LiteralPath $cmdFile -Value ($cmdRows -join "`r`n")
            }

            $diskBytes = $null
            $diskRate = $null
            $unattributed = $null
            if ($null -ne $disk) {
                if ($null -ne $prevDisk) {
                    $frequency = [double]$disk.Frequency_PerfTime
                    $dt = ([double]$disk.Timestamp_PerfTime - [double]$prevDisk.Timestamp_PerfTime) / $frequency
                    if ($dt -gt 0) {
                        $rawDelta = [double]$disk.DiskWriteBytesPersec - [double]$prevDisk.DiskWriteBytesPersec
                        if ($rawDelta -ge 0) {
                            $diskBytes = [uint64]$rawDelta
                            $diskRate = [uint64]($rawDelta / $dt)
                            $unattributed = [long]$diskBytes - [long]$procSum
                            $diskAnomalyNotified = $false
                        } elseif (-not $diskAnomalyNotified) {
                            $diskAnomalyNotified = $true
                            Add-Diagnostic 'disk_counter_reset' 'write counter went backwards; interval skipped'
                            if (-not $Quiet) { Write-Warning 'Disk write counter went backwards; interval skipped.' }
                        }
                    } elseif (-not $diskAnomalyNotified) {
                        $diskAnomalyNotified = $true
                        Add-Diagnostic 'disk_perf_clock' ("perf timestamp did not advance (dt={0:N6}s); interval skipped" -f $dt)
                        if (-not $Quiet) { Write-Warning 'Disk perf timestamp did not advance; interval skipped.' }
                    }
                }
                $prevDisk = $disk
            }

            if ($null -ne $diskBytes) {
                Add-ContentWithRetry -LiteralPath $diskFile -Value (
                    $utcStr + ',' + $localStr + ',' + [math]::Round($interval, 2) + ',' +
                    $diskBytes + ',' + $diskRate + ',' + $procSum + ',' + $unattributed)
            }

            if (-not $Quiet) {
                $topText = ($top.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 3 |
                    ForEach-Object { $_.Key + '=' + [math]::Round($_.Value / 1MB, 2) + 'MB' }) -join '  '
                $rateText = if ($null -ne $diskRate) { [math]::Round($diskRate / 1MB, 2).ToString() + ' MB/s' } else { 'n/a' }
                Write-Host ("[{0}] disk={1} procs={2} MB | {3}" -f $localStr, $rateText,
                    [math]::Round($procSum / 1MB, 2), $topText)
            }
        } catch {
            Add-Diagnostic 'tick_error' $_.Exception.Message
            if (-not $Quiet) { Write-Warning ("Tick {0} error: {1}" -f $tickIndex, $_.Exception.Message) }
        }

        if ($Ticks -gt 0 -and $tickIndex -ge $Ticks) { break }

        $elapsed = ((Get-Date) - $tickStart).TotalSeconds
        $remaining = $IntervalSec - $elapsed
        if ($remaining -gt 0) { Start-Sleep -Milliseconds ([int]($remaining * 1000)) }
    }
} finally {
    if (-not $Quiet) { Write-Host 'Stopped.' }
    $done = [pscustomobject]@{ stopped_local = (Get-Date).ToString('yyyy-MM-dd HH:mm:ss'); ticks = $tickIndex } |
        ConvertTo-Json -Compress
    Add-Content -LiteralPath (Join-Path $OutDir 'sessions.jsonl') -Encoding ASCII -Value $done
    [void]$instanceMutex.ReleaseMutex()
    $instanceMutex.Dispose()
}
