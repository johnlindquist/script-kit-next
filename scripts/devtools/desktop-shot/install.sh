#!/bin/bash
# Installs a new, user-local app only; never replaces an existing sender.
set -eu -o pipefail
here=$(cd "$(dirname "$0")" && pwd)
sdk=${SDKROOT:-$(xcrun --sdk macosx --show-sdk-path)}
[ -f "$sdk/System/Library/Frameworks/ScreenCaptureKit.framework/Headers/SCScreenshotManager.h" ] || { echo 'A macOS 14.2+ SDK is required; set SDKROOT and CC.' >&2; exit 2; }
parent="$HOME/Applications"; dest="$parent/Share Desktop Screenshot.app"
mkdir -p "$parent"; [ ! -e "$dest" ] && [ ! -L "$dest" ] || { echo "Already exists, not replacing: $dest" >&2; exit 2; }
# Reserve this exact name exclusively before writing any bundle content.
mkdir -m 700 "$dest"; trap 'rm -rf -- "$dest"' EXIT
mkdir -p "$dest/Contents/MacOS"
/usr/bin/plutil -create xml1 "$dest/Contents/Info.plist"
p="$dest/Contents/Info.plist"
for pair in 'CFBundleIdentifier:dev.scriptkit.share-desktop-shot' 'CFBundleDisplayName:Share Desktop Screenshot' 'CFBundleName:Share Desktop Screenshot' 'CFBundleExecutable:DesktopShot' 'CFBundlePackageType:APPL' 'CFBundleVersion:1' 'CFBundleShortVersionString:1.0' 'LSMinimumSystemVersion:14.2'; do /usr/bin/plutil -insert "${pair%%:*}" -string "${pair#*:}" "$p";done
/usr/bin/plutil -insert LSUIElement -bool YES "$p"
"${CC:-clang}" -fobjc-arc -isysroot "$sdk" -mmacosx-version-min=14.2 -framework AppKit -framework ScreenCaptureKit -framework CoreGraphics "$here/DesktopShot.m" -o "$dest/Contents/MacOS/DesktopShot"
/usr/bin/codesign --sign - "$dest"; /usr/bin/codesign --verify --strict "$dest"
trap - EXIT
printf '%s\n' "$dest"
