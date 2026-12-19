#!/bin/sh
set -eu

if [ "$(uname -s)" != Darwin ]; then
    echo "Build the macOS app on a Mac with Xcode Command Line Tools." >&2
    exit 1
fi

cd "$(dirname "$0")/.."
target=$(rustc -vV | sed -n 's/^host: //p')
version=$(cargo pkgid --locked --package disk-write-gui)
version=${version##*#}
version=${version##*@}
build_dir=${CARGO_TARGET_DIR:-target}
app="dist/SSD Write Monitor.app"

export MACOSX_DEPLOYMENT_TARGET=${MACOSX_DEPLOYMENT_TARGET:-11.0}
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
binary="$app/Contents/MacOS/disk-write-gui"
if [ "$#" -eq 3 ] && [ "$1" = "--universal" ]; then
    lipo -create "$2" "$3" -output "$binary"
    lipo "$binary" -verify_arch arm64 x86_64
    chmod 755 "$binary"
    target=universal
elif [ "$#" -eq 0 ]; then
    cargo build --locked --release --target "$target" --target-dir "$build_dir" --bin disk-write-gui
    install -m 755 "$build_dir/$target/release/disk-write-gui" "$binary"
else
    echo "Usage: $0 [--universal ARM64_BINARY X86_64_BINARY]" >&2
    exit 1
fi
cp assets/icon/monitor.icns LICENSE NOTICE assets/*.txt docs/THIRD-PARTY-NOTICES.txt "$app/Contents/Resources/"
cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key><string>disk-write-gui</string>
    <key>CFBundleIdentifier</key><string>io.github.silenf.ssd-write-monitor</string>
    <key>CFBundleIconFile</key><string>monitor.icns</string>
    <key>CFBundleName</key><string>SSD Write Monitor</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict "$app"

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
ditto "$app" "$stage/SSD Write Monitor.app"
ln -s /Applications "$stage/Applications"
dmg="dist/SSD-Write-Monitor-macOS-$target.dmg"
hdiutil create -ov -volname "SSD Write Monitor" -fs HFS+ -srcfolder "$stage" -format UDZO "$dmg"
hdiutil verify "$dmg"
shasum -a 256 "$dmg"
