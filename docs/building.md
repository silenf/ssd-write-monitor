# Building and releasing

Use current stable [Rust](https://rustup.rs/) with Cargo, Clippy and rustfmt. The macOS dependencies require Rust 1.95 or later. Run commands from the repository root. Commit `Cargo.lock` to keep source builds and releases on the same dependencies.

## Windows

With Visual Studio C++ Build Tools and the Windows SDK, use the default MSVC toolchain. The x64 target statically links the C runtime so the portable executable can run without a separate Visual C++ Redistributable installation.

```powershell
cargo build --release --locked
.\target\release\disk-write-gui.exe
```

For the GNU build, install MinGW-w64 with `gcc`, `ar`, `dlltool` and `windres` on `PATH`. The build script also checks `C:\msys64\mingw64\bin`.

```powershell
rustup target add x86_64-pc-windows-gnu
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build.ps1
```

The script writes `dist\DiskWriteGUI.exe` and prints its SHA-256 hash. The executable includes its icon, version information, fonts and license notices.

## macOS

Install Xcode Command Line Tools. To build for the current Mac:

```sh
sh scripts/build-macos.sh
open "dist/SSD Write Monitor.app"
```

To build a universal disk image on one Mac:

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
export MACOSX_DEPLOYMENT_TARGET=11.0
cargo build --locked --release --target aarch64-apple-darwin --target x86_64-apple-darwin
sh scripts/build-macos.sh --universal \
  target/aarch64-apple-darwin/release/disk-write-gui \
  target/x86_64-apple-darwin/release/disk-write-gui
```

The script checks both architectures with `lipo`, signs the app ad hoc, and creates a verified DMG with an Applications shortcut. Ad hoc signing provides no Apple Developer ID or notarization.

## Tests

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Tests include a read of the current process's native counters. CSV tests use temporary directories. For manual tests, point `SSD_LOG_DIR` to an empty temporary folder. Run capture, change the interval, minimize to the tray or menu bar, restore and save a snapshot. Confirm that **Close app** stops capture.

## Updating assets and notices

The icon source is [monitor.svg](../assets/icon/monitor.svg). All normal builds use pre-rendered files. To change the artwork or update dependency notices, use Python 3.10 or newer:

```sh
python -m pip install Pillow==12.3.0 resvg-py==0.5.0
python scripts/render-icon.py
cargo install cargo-about --version 0.9.3 --locked
python scripts/notices.py
```

Review the generated notices and the licenses of new dependencies before distributing binaries.

## Release checklist

1. Update the version in `Cargo.toml`, refresh `Cargo.lock` and notices, and add a changelog entry. Run the tests above.
2. Push the reviewed commit to `main`. [Desktop builds](../.github/workflows/build.yml) runs Windows, Apple silicon and Intel jobs. The packaging job combines both Mac binaries and tests the app from the mounted image.
3. Download the `windows-x64` and `macos-universal` artifacts from that commit's successful run. Extract the EXE and DMG. Add `docs/THIRD-PARTY-NOTICES.txt` and create `SHA256SUMS.txt` for the three files.
4. Draft a GitHub release tagged `v<version>` at that same commit. Include the installation instructions, signing status and known limitations. Verify the downloads and checksums before publishing. Keep the filenames stable for the README download links.
