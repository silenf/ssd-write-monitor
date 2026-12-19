# Using SSD Write Monitor

[Downloads](https://github.com/silenf/ssd-write-monitor/releases/latest) · [Build from source](building.md) · [Project home](../README.md)

## Verify a download

Download the executable or disk image and `SHA256SUMS.txt` from the **same release**. Compare the 64 hexadecimal characters for your file with its entry in the checksum list. A mismatch means you should discard the file. Checksums detect changes or incomplete transfers; they do not verify the publisher's identity.

Windows PowerShell, in the download folder:

```powershell
Get-FileHash .\SSD-Write-Monitor-Windows-x64.exe -Algorithm SHA256
```

macOS Terminal, in the download folder:

```sh
shasum -a 256 SSD-Write-Monitor-macOS-universal.dmg
```

These community builds have no publisher certificate. Windows SmartScreen or macOS Gatekeeper may block them. On a managed device, check with your administrator. You can also [compile the source](building.md). Do not disable system-wide protections.

## Measure a workload

Start with **Resume Capture**. Wait for a baseline and one complete sample before starting the workload. Under **Settings**, the logger interval controls sampling (1–300 seconds, default 10). **Auto refresh** controls how often the dashboard reads the logs. Slow system queries can extend a sample; the logger records elapsed time.

Select **Last 15m** for a short experiment. A longer range helps distinguish a background task that writes every few minutes from one brief spike. **Custom range** accepts 1–168 hours. Choose **Write Rate** to spot bursts and **Cumulative** to see how much was written in total.

**Reset Stats** changes the current summary without deleting saved logs. **Ignore List** filters the display. It does not prevent sampling or remove an application's previous records. Capture starts paused each time you launch.

## Compare two captures

Suppose you want to know whether enabling a project's build cache reduced disk activity. Start with the cache disabled.

1. Use a fresh log folder for each run so the selected period cannot include an earlier test. Set [`SSD_LOG_DIR`](#local-data) before launching. Keep the sampling interval and build inputs consistent. Select a time range longer than the entire test.
2. Start capture and wait for a rate. Run the build. After it finishes, leave capture running for another interval to include delayed writes.
3. Choose **Pause Capture**, then **Snapshots** and **Create Snapshot**. Select **Open folder** and keep the three files together. Give the folder a descriptive name, such as `before`.
4. Close the app, enable the cache and repeat with a separate log folder. Compare **Total written** in both HTML reports, then compare the build process in **Top writers**. Check the reported coverage before interpreting a difference.

![Snapshots with a report, chart series and combined log from the same test](images/snapshots.webp)

| Snapshot file | What it contains | When to use it |
| --- | --- | --- |
| `observatory-report-*.html` | Totals, peak rate, projections and leading apps | Open locally in a browser for a quick comparison. |
| `observatory-chart-*.csv` | Physical and process bytes, rates and sample durations | Compare activity over time. Sum the byte columns for totals; rates depend on interval length. |
| `observatory-log-*.csv` | Physical samples and individual process records | Filter `kind` to `process`, then group by `name`. Adding `sample` and `process` rows together mixes two counters. |

Snapshots use the loaded data for the selected period. A search or ignored app changes what you see in the table. Review the exported files before sharing them.

## Inspect a single writer

In **Processes**, search by application name and select a row to open **File Activity** for that application. Choose **Clear filter** and clear the search box to return to all writers. You can also search **Processes** by category or PID, but **File Activity** matches the search text against process names only.

![File Activity shows sample time, process, command, PID, bytes and rate](images/activity.webp)

This view shows up to 120 recent process samples. **Largest write** is the most data attributed to a process in one displayed interval. An interval can contain many writes. **Command / Path** comes from the process command line and cannot identify the destination of a write.

## Leave capture running

![The Windows close dialog offers Minimize to tray, Minimize, and Close app](images/close.png)

- **Minimize** keeps the window on the taskbar or in the Dock.
- **Minimize to tray** on Windows or **Keep in menu bar** on macOS hides the window. Active capture continues. Click the Windows icon or choose **Open SSD Monitor** from the icon's menu to restore it.
- **Close app** stops capture and exits. **Quit…** from the tray and **Command+Q** on macOS show the same prompt. Escape cancels.

If Windows cannot register the tray icon, the window stays visible. Use **Minimize** or retry once the tray is available.

## Keyboard shortcuts

| Action | Windows | macOS |
| --- | --- | --- |
| Switch views, in sidebar order | `1`–`5` | `1`–`5` |
| Focus search | `Ctrl+K` | `Command+K` |
| Settings | `Ctrl+,` | `Command+,` |
| Dismiss a dialog | `Esc` | `Esc` |

## Interpreting the numbers

**Physical writes** come from block-device counters across the computer. **Drives** reports capacity for the system volume. On computers with multiple disks, these figures cover different devices. A write can overwrite existing data, so bytes written are not the same as space used or flash wear.

**Process writes** describe activity attributed to each process by the OS. Buffering, cache flushes, device I/O and file system metadata can make these totals disagree with physical writes. Windows also counts some pipe writes. Both **Top Writer Share** and the **Processes** table divide an application's writes by the total recorded for all processes. Processes that exit between samples or deny access can be missed. A change in process creation time starts a new baseline even if the PID is reused.

![Processes ranked by total bytes over a sample period](images/processes.png)

In this example, the leading app accounts for 4.84 GB of 8.30 GB of process writes, or about 58.3%. The **Write Rate** column averages over time. An app can rank first in total bytes even after its latest write rate falls to zero.

### Platform counters and estimates

- **Windows:** WMI supplies `Win32_Process.WriteTransferCount` and the raw `PhysicalDisk` `_Total`. Rates use the provider's performance clock when available. If `_Total` is absent and only one disk is visible, the app uses it and logs the fallback. Multiple ambiguous instances leave a gap.
- **macOS:** `proc_pid_rusage` supplies process writes. IOKit supplies block-driver counters. The app counts a driver once even when several APFS volumes share it. A change in the device set requires a new baseline.
- **Write Ops** estimates operations per second assuming 32 KiB per write. Daily projections extrapolate the observation window. The app uses powers of 1024 for displayed byte units.
- **SMART and lifespan:** availability depends on hardware, drivers and permissions. The estimate extrapolates wear or endurance data and cannot predict a failure date. macOS currently reports volume usage without SMART.

## Local data

| Platform | Default directory |
| --- | --- |
| Windows | `%LOCALAPPDATA%\ssd-write-logger\logs` |
| macOS | `~/Library/Application Support/ssd-write-logger/logs` |

Set `SSD_LOG_DIR` before launching to use a different folder. Use a private local folder. The app reads and appends existing [daily CSV files](legacy-windows.md#log-files). `procs-*.csv` contains command lines, which can include credentials and personal paths. `sessions.jsonl` records capture boundaries; `diagnostics.log` records errors and counter changes. Snapshots go in `exports/`.

Closing the app keeps your logs. To clear history, stop capture, close the app and move the daily files to a private backup folder. Delete the backup only when you are sure you no longer need it. Remove the app by deleting the executable or application bundle. The desktop app does not install a service.

## Troubleshooting

| Symptom | Check |
| --- | --- |
| **Waiting** or an empty chart | Wait one complete interval after the baseline. Check the selected time range, Auto refresh and `diagnostics.log`. |
| **Another capture is active** | Close the other monitor or stop the [legacy logger](legacy-windows.md#removing-the-scheduled-task). The GUI leaves old scheduled tasks unchanged. |
| Capture stops | Three failures without a successful data sample stop capture. Check folder permissions, free space and diagnostics before resuming. |
| Missing app icon | The executable may have moved or access may be restricted. An older log with no recorded path may use the installed app's icon. |
| **SMART n/a** | Some Windows devices require administrator access; others expose no reliability counters. Normal capture does not require elevation. |
