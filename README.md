<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/images/header-still.webp">
  <img width="100%" src="docs/images/header.webp" alt="SSD Write Monitor — See which apps write the most data.">
</picture>

<p align="center">
  <a href="https://github.com/silenf/ssd-write-monitor/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/silenf/ssd-write-monitor?style=for-the-badge&amp;color=ff913a&amp;label=Release"></a>
  <a href="https://github.com/silenf/ssd-write-monitor/actions/workflows/build.yml"><img alt="Desktop builds" src="https://img.shields.io/github/actions/workflow/status/silenf/ssd-write-monitor/build.yml?branch=main&amp;style=for-the-badge&amp;label=Build"></a>
  <a href="https://github.com/silenf/ssd-write-monitor/releases"><img alt="Total downloads" src="https://img.shields.io/github/downloads/silenf/ssd-write-monitor/total?style=for-the-badge&amp;color=66bca7&amp;label=Downloads"></a>
  <a href="LICENSE"><img alt="Apache 2.0 license" src="https://img.shields.io/badge/license-Apache_2.0-9db9d6?style=for-the-badge"></a>
</p>

<p align="center">
  <a href="#install">Install</a> &nbsp;·&nbsp;
  <a href="#tour">Tour</a> &nbsp;·&nbsp;
  <a href="#your-first-capture">First capture</a> &nbsp;·&nbsp;
  <a href="docs/guide.md">User guide</a> &nbsp;·&nbsp;
  <a href="docs/building.md">Build from source</a>
</p>

**SSD Write Monitor** shows which apps keep writing when your computer seems idle. Compare a sudden burst with an hour of steady writes, inspect the processes involved, and save a report to check whether a change helped.

<p align="center">
  <a href="https://github.com/silenf/ssd-write-monitor/releases/latest/download/SSD-Write-Monitor-Windows-x64.exe"><img width="278" src="docs/images/windows.png" alt="Download for Windows x64 · Portable EXE"></a>
  &nbsp;
  <a href="https://github.com/silenf/ssd-write-monitor/releases/latest/download/SSD-Write-Monitor-macOS-universal.dmg"><img width="278" src="docs/images/macos.png" alt="Download for macOS · Universal DMG for Apple silicon and Intel"></a>
</p>

<p align="center">
  <a href="https://github.com/silenf/ssd-write-monitor/releases/latest">Release notes</a> &nbsp;·&nbsp;
  <a href="https://github.com/silenf/ssd-write-monitor/releases/latest/download/SHA256SUMS.txt">SHA-256 checksums</a>
</p>

![Overview: write rate over an hour, the four leading writers, drive metrics and the top app’s share of process writes](docs/images/overview.png)

*Windows preview with simulated writes. The numbers illustrate the interface and do not benchmark the apps shown.*

## Install

The native Rust app runs its own sampler. You can start measuring without an account, a service, a scheduled task or PowerShell.

| Platform | Download | Installation |
| --- | --- | --- |
| Windows x64 | [Portable EXE](https://github.com/silenf/ssd-write-monitor/releases/latest/download/SSD-Write-Monitor-Windows-x64.exe) | Save the file where you want to keep it and run it. No installer is required. |
| macOS 11 or later | [Universal DMG](https://github.com/silenf/ssd-write-monitor/releases/latest/download/SSD-Write-Monitor-macOS-universal.dmg) | Open the disk image, drag **SSD Write Monitor** into **Applications**, then eject the image. The same app runs on Apple silicon and Intel. |

> [!IMPORTANT]
> The Windows EXE is unsigned. The Mac app is ad hoc signed without Apple notarization. SmartScreen or Gatekeeper may block launch. [Verify your download](docs/guide.md#verify-a-download) or [build from source](docs/building.md).

<details>
<summary><strong>Already using the Windows PowerShell logger?</strong></summary>

The desktop app can read your existing CSV files. Stop the old logger before choosing **Resume Capture**. The two samplers share a lock to prevent duplicate records. Installing the app leaves your scheduled task unchanged. See [switching from the legacy logger](docs/legacy-windows.md).

</details>

## Tour

The **Overview** chart answers two different questions. Use **Write Rate** to see *when* the disk was busy. Switch to **Cumulative** to see *how much* data reached it. Select any preview below to enlarge it.

<table>
  <tr>
    <td width="50%" valign="top">
      <strong>Processes</strong><br><br>
      <a href="docs/images/processes.png"><img width="100%" src="docs/images/process-list.webp" alt="Processes ranked by total bytes, with rate, estimated operations and share"></a><br><br>
      Sort by total bytes or average rate. Instances with the same process name appear together.
    </td>
    <td width="50%" valign="top">
      <strong>File Activity</strong><br><br>
      <a href="docs/images/activity.webp"><img width="100%" src="docs/images/activity.webp" alt="Write samples with time, application, command, PID, bytes and rate"></a><br><br>
      Select a process to inspect its recent samples, PID and available command line. Individual file paths are not tracked.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>Drives</strong><br><br>
      <a href="docs/images/drives.webp"><img width="100%" src="docs/images/drives.webp" alt="Volume details, unavailable SMART values and a chart of hourly disk writes"></a><br><br>
      Check system volume usage and hourly write spikes. Windows can also show SMART data when the drive and permissions allow it.
    </td>
    <td width="50%" valign="top">
      <strong>Snapshots</strong><br><br>
      <a href="docs/images/snapshots.webp"><img width="100%" src="docs/images/snapshots.webp" alt="A saved HTML report, chart CSV and log CSV in the Snapshots view"></a><br><br>
      Open an HTML report in a browser or compare two runs in a spreadsheet using the log and chart CSVs.
    </td>
  </tr>
</table>

## Your first capture

1. **Set a baseline.** Choose **Resume Capture**. The first reading establishes the counters. Wait one more interval (10 seconds by default) for a rate.
2. **Reproduce the activity.** Start a build, sync a folder or leave the machine idle. Choose **Last 15m** for a short test.
3. **Investigate a spike.** Hover over the chart to see the leading writer at that moment. In **Processes**, sort by **Total Written** to find the biggest writer over the whole period. Select a row to inspect its samples.
4. **Save the result.** Choose **Pause Capture**, then **Snapshots** and **Create Snapshot**. Repeat the same workload after making a change. [Compare the reports](docs/guide.md#compare-two-captures).

<details>
<summary><strong>Can I close the window while recording?</strong></summary>

Yes. Choose **Minimize to tray** on Windows or **Keep in menu bar** on macOS. Choose **Open SSD Monitor** from the icon menu to return. **Minimize** keeps the window on the taskbar or in the Dock. **Close app** stops capture and exits.

<img src="docs/images/close.png" width="500" alt="Windows close dialog with tray, minimize and exit options">

</details>

## How to read the numbers

In the sample above, `chrome.exe` wrote **4.84 GB** out of **8.30 GB** attributed to processes. That gives it a **58.3%** share. The drives recorded **10.24 GB** over the same period. Why the difference?

The operating system counts application I/O and physical disk writes separately. Caching can delay a write, file system metadata adds work, and some process I/O never reaches a disk. Use the process table to compare apps and the physical chart to measure the machine. Neither measures flash wear directly.

<details>
<summary><strong>Does the chart cover only the drive in the toolbar?</strong></summary>

Physical writes cover the disks reported by the OS. The toolbar and capacity figures describe the system volume. On a machine with multiple drives, you cannot use those figures to assign a process's writes to one SSD.

</details>

<details>
<summary><strong>Why are SMART health and estimated life blank?</strong></summary>

Some Windows drives and controllers do not expose reliability counters. Others require elevated access. Normal capture works without them. macOS currently shows volume capacity without SMART. A missing reading is not a health diagnosis.

</details>

<details>
<summary><strong>Where does my data go?</strong></summary>

Capture writes daily CSV files on your computer. Closing the app preserves them. [See the folders, cleanup instructions and <code>SSD_LOG_DIR</code> override](docs/guide.md#local-data).

**Keep raw logs private.** Command lines can contain credentials and personal paths. Inspect reports and screenshots before sharing them.

</details>

## Documentation and development

| I want to… | Start here |
| --- | --- |
| Adjust sampling, use shortcuts or fix an empty chart | [User guide](docs/guide.md) · [Troubleshooting](docs/guide.md#troubleshooting) |
| Understand WMI, macOS counters and estimates | [Interpreting the numbers](docs/guide.md#interpreting-the-numbers) · [CSV schemas](docs/legacy-windows.md#log-files) |
| Build, test or package the app | [Build guide](docs/building.md) · [Desktop builds](https://github.com/silenf/ssd-write-monitor/actions/workflows/build.yml) |
| Follow changes or contribute | [Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) · [Open an issue](https://github.com/silenf/ssd-write-monitor/issues/new/choose) |
| Report a security concern | [Private reporting instructions](SECURITY.md) |

## License

The app and original artwork are licensed under [Apache 2.0](LICENSE). Bundled fonts and libraries retain their own licenses. See [NOTICE](NOTICE) and [third-party notices](docs/THIRD-PARTY-NOTICES.txt).
