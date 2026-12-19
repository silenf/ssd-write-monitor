# Legacy Windows scripts

The [desktop app](../README.md) runs its own sampler. These scripts remain available for earlier installations and command-line use. Run the commands from the repository root. To switch to desktop capture, [remove the scheduled task](#removing-the-scheduled-task) or stop the old logger first. Both use the same mutex.

Three PowerShell scripts that answer "what is writing to my disk, and how much?" The logger samples per-process write counters and the physical disk counter into daily CSV files; the report turns those files into ranked writers and GB/day estimates; the installer runs the logger as a scheduled task at logon.

No administrator rights are needed for logging or reporting. Elevated rights only change the scheduled task's run level (needed by `-AtStartup`, and useful later if you inspect Defender exclusions or the Windows Search index).

### Script quick start

```powershell
# One-off session; Ctrl+C stops it
powershell -NoProfile -ExecutionPolicy Bypass -File .\disk-write-logger.ps1 -IntervalSec 10

# Or install it to run hidden at every logon
powershell -NoProfile -ExecutionPolicy Bypass -File .\install-disk-write-logger.ps1 -IntervalSec 10

# Summarize the last 24 hours (run while or after the logger has collected data)
powershell -NoProfile -ExecutionPolicy Bypass -File .\disk-write-report.ps1 -Hours 24
```

Logs default to `%LOCALAPPDATA%\ssd-write-logger\logs`, deliberately outside OneDrive so continuous appends do not trigger cloud sync.

### Scripts

| Script | Purpose |
| --- | --- |
| `disk-write-logger.ps1` | Samples counters every interval and appends CSV rows. Single instance per session (named mutex `SsdWriteLogger`). |
| `disk-write-report.ps1` | Reads the CSVs and prints totals, top processes/PIDs, and hourly breakdown. Read-only. |
| `install-disk-write-logger.ps1` | Registers, starts, or removes the scheduled task `SsdWriteLogger`. |

### Logger parameters

| Parameter | Default | Meaning |
| --- | --- | --- |
| `-IntervalSec` | `10` | Sampling period, 1–3600 seconds. |
| `-OutDir` | `%LOCALAPPDATA%\ssd-write-logger\logs` | Log directory; created if missing. |
| `-Ticks` | `0` | Stop after N samples; `0` runs until interrupted. |
| `-Quiet` | off | Suppress console output; warnings and diagnostics still go to disk. |

### Report parameters

| Parameter | Default | Meaning |
| --- | --- | --- |
| `-Hours` | `24` | Look-back window, 0.1–8760 hours. |
| `-Top` | `15` | Rows in the process and PID tables. |
| `-LogDir` | `%LOCALAPPDATA%\ssd-write-logger\logs` | Directory to read CSVs from. |

### Installer parameters

| Parameter | Default | Meaning |
| --- | --- | --- |
| `-IntervalSec` | `10` | Passed through to the logger. |
| `-AtStartup` | off | Trigger at boot instead of logon; requires an elevated PowerShell. |
| `-Uninstall` | off | Stop and remove the scheduled task. Log files are kept. |

The task runs hidden with no execution time limit, restarts up to three times on failure, and ignores new instances if one is already running. Its run level is `Limited` for a normal shell and `Highest` for an elevated one. To change the interval later, rerun the installer with the new value; it overwrites the task definition with `-Force`.

## Log files

Files roll over by local date (`YYYY-MM-DD`). The desktop app writes UTF-8; the legacy scripts write ASCII.

| File | Row per | Columns |
| --- | --- | --- |
| `proc-YYYY-MM-DD.csv` | PID with writes in an interval | `ts_utc,ts_local,interval_sec,pid,name,start,bytes_window,lifetime_bytes` |
| `disk-YYYY-MM-DD.csv` | interval with a valid disk delta | `ts_utc,ts_local,interval_sec,disk_bytes_window,disk_bytes_per_sec,proc_bytes_window,unattributed_bytes` |
| `procs-YYYY-MM-DD.csv` | process identity (once per `pid|start`) | `ts_utc,pid,name,start,cmdline` |
| `sessions.jsonl` | logger start and stop | Local timestamps, interval, output directory, tick count; the legacy logger also records computer, user, and elevation |
| `diagnostics.log` | failed sample, changed disk counter, or fallback | `ts_utc,kind,detail` |

## Reading the legacy Windows counters

- `bytes_window` is the change in `Win32_Process.WriteTransferCount` since the previous sample, keyed by PID **and** creation time, so a recycled PID is not attributed to its predecessor. `lifetime_bytes` is the cumulative value.
- `disk_bytes_window` comes from the raw `PhysicalDisk` `_Total` write counter and is the ground truth for physical writes. `WriteTransferCount` also counts writes to pipes and devices and counts buffered writes when issued; the difference (`unattributed_bytes`) includes cache flushing, NTFS journal/metadata, and write amplification.
- The first tick only establishes a baseline, so it produces no disk row. Process rows exist only for intervals with a nonzero delta; `disk-*.csv` is the row-per-tick series used for coverage.
- If the physical counter is unavailable, resets backwards, or its perf timestamp does not advance, that interval's disk row is skipped and a reason is written to `diagnostics.log` (`disk_snapshot_failed`, `disk_counter_reset`, `disk_perf_clock`). A missing `_Total` instance triggers a `disk_total_fallback` note and uses the largest counter instead.
- WMI providers are warmed up before the first sample so their one-time load cost does not inflate the first interval.

## Report output

The report covers four sections: process-attributed and physical totals with GB/day, top processes, top PIDs with command lines, and the last 24 hourly buckets with each hour's top writer. `svchost.exe` command lines are annotated with their hosted service names at collection time.

GB/day is extrapolated only when the window covers at least 0.5 hours; coverage is measured from disk-row timestamps plus one sample interval, not from process rows (an idle machine has no process rows). Shorter windows print the covered duration instead. The PID table is limited to the first 140 characters of each command line.

## Removing the scheduled task

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\install-disk-write-logger.ps1 -Uninstall
```

This stops and unregisters the scheduled task. Logs under the output directory are left intact; delete them manually if you no longer need them.
