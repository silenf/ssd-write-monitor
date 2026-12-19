# Contributing

For a bug, open an [issue](https://github.com/silenf/ssd-write-monitor/issues/new/choose) with your OS, processor architecture, app version and steps to reproduce. Use synthetic process names and paths. For security reports, follow [SECURITY.md](SECURITY.md).

1. Fork the repository and create a branch from `main`.
2. Follow the [build guide](docs/building.md). Set `SSD_LOG_DIR` to a temporary folder before experimenting.
3. Keep changes focused. Add a regression test for fixes. For interface changes, include a screenshot with sample data and check the minimum window size of 1080 × 720.
4. Run formatting, Clippy and tests. Mention which platforms you tested and any platform-specific limitations in the pull request.

Keep saved CSV files readable and distinguish missing counters from zero writes. Native platform code lives in `src/counters/`, `src/system.rs` and `src/desktop.rs`. The capture worker is in `src/control.rs`; the dashboard is in `src/app.rs`.

Contributions are covered by the project's [Apache 2.0 license](LICENSE).
