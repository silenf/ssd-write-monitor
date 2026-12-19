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

For example, to compare two builds of a project, select **15 minutes**, run the first build and save a snapshot. Repeat with the second build over a comparable window. Keep unrelated background activity similar. Choose **Write Rate** to spot bursts and **Cumulative** to see how much was written in total.

**Reset Stats** changes the current summary without deleting saved logs. **Ignore List** filters the display. It does not prevent sampling or remove an application's previous records. Capture starts paused each time you launch.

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
