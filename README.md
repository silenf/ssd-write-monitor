<p align="center">
  <img src="assets/icon/monitor.png" width="104" height="104" alt="">
</p>
<h1 align="center">SSD Write Monitor</h1>
<p align="center">Find out which apps write the most data to your drives.</p>
<p align="center">
  <a href="https://github.com/silenf/ssd-write-monitor/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/silenf/ssd-write-monitor?color=de7337&amp;label=release"></a>
  <a href="https://github.com/silenf/ssd-write-monitor/actions/workflows/build.yml"><img alt="Desktop builds" src="https://github.com/silenf/ssd-write-monitor/actions/workflows/build.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="Apache 2.0 license" src="https://img.shields.io/badge/license-Apache_2.0-647f91"></a>
</p>
<p align="center">
  <strong><a href="https://github.com/silenf/ssd-write-monitor/releases/latest/download/SSD-Write-Monitor-Windows-x64.exe">Windows x64 · EXE</a></strong>
  &nbsp; · &nbsp;
  <strong><a href="https://github.com/silenf/ssd-write-monitor/releases/latest/download/SSD-Write-Monitor-macOS-universal.dmg">macOS Universal · DMG</a></strong>
  &nbsp; · &nbsp;
  <a href="https://github.com/silenf/ssd-write-monitor/releases/latest">Release notes &amp; checksums</a>
</p>

![Overview showing a rising write rate, the four most active applications, and their share of writes](docs/images/overview.png)

*Windows dashboard with sample data. The numbers illustrate the interface and do not benchmark the apps shown.*

SSD Write Monitor is a native Rust desktop app for Windows and macOS. Compare what applications write with the data that reaches your disks. Capture runs on your computer, with no account, background service, scheduled task or PowerShell dependency.

## Get started

1. **Windows:** run the portable `.exe`. **macOS:** open the `.dmg` and drag **SSD Write Monitor** into Applications. The universal app includes Apple silicon and Intel builds.
2. Choose **Resume Capture**. The first reading sets a baseline. Allow another interval (10 seconds by default) for the first rate.
3. Reproduce the activity you want to measure. Hover over a spike to see the leading writer, then open **Processes** to compare totals.
4. Choose **Pause Capture** when finished. To keep collecting samples, close the window and select **Minimize to tray** or **Keep in menu bar**.

The Windows executable is unsigned. The Mac app is ad hoc signed and has no Apple notarization. Your OS may warn or block launch. [Verify the download](docs/guide.md#verify-a-download) or [build from source](docs/building.md).

## Investigate a spike

| View | What to look for |
| --- | --- |
| **Overview** | Compare the write rate with cumulative volume over the same period. A brief peak can matter less than a steady trickle. |
| **Processes** | Sort by total bytes, rate or share. Multiple instances of the same application appear together. |
| **Drives** | Check system volume capacity and available Windows SMART readings. Some devices require elevated access. macOS reports capacity only. |
| **File Activity** | Inspect the time, PID and command line for a process sample. The monitor cannot identify individual files written. |
| **Snapshots** | Save the chart and process data as CSV files and an HTML report for later comparison. |

<details>
<summary>See the process table</summary>

![Processes sorted by total writes, with app icons and write shares](docs/images/processes.png)

</details>

**Privacy:** capture saves daily CSV files locally. Command lines may include private paths, arguments or credentials. Review any logs, reports and screenshots before sharing. [Storage locations and retention](docs/guide.md#local-data).

## Documentation

- [User guide](docs/guide.md) · capture, shortcuts, background operation and troubleshooting
- [How the counters work](docs/guide.md#interpreting-the-numbers) · physical writes, process totals and estimates
- [Build and package](docs/building.md) · prerequisites, tests, icons and release artifacts
- [Legacy Windows logger](docs/legacy-windows.md) · script options, CSV schemas and migration
- [Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md)

## License

The app and its original icon are available under the [Apache License 2.0](LICENSE). Bundled fonts and libraries retain their own licenses. See [NOTICE](NOTICE) and [third-party notices](docs/THIRD-PARTY-NOTICES.txt).
