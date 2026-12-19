# Changelog

## 0.10.0 — First public release

- Compare application writes with physical disk activity in five dashboard views.
- Start and pause native sampling on Windows and macOS. Change the interval during capture.
- Identify writers by their application icons, inspect command lines, and export CSV and HTML snapshots.
- Minimize to the taskbar, Dock, Windows tray or macOS menu bar while capture continues.
- Read existing Windows logger files and prevent duplicate capture when the legacy sampler is active.

**Limitations:** the Windows executable is unsigned. The macOS app is ad hoc signed without notarization or SMART support. Windows SMART readings depend on device support and permissions.
