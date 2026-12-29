#!/bin/sh
# Builds MathGUI.app around a mathgui binary: Contents/MacOS/mathgui, the icon in
# Contents/Resources (compiled from crates/mathgui/assets/MathGUI.icon by Xcode's actool, 26
# or newer: Assets.car, which adapts to light, dark, tinted and clear mode on macOS 26 and
# newer, and MathGUI.icns for older ones), the licenses beside it, and Contents/Info.plist,
# which makes MathGUI the app of worksheets (.mgw).
#
#   packaging/macos/bundle.sh BINARY VERSION OUTDIR    # writes OUTDIR/MathGUI.app
#
# VERSION is the workspace's (0.1.0, or 0.1.0-rc.1, of which the bundle keeps 0.1.0).
# Signing and notarizing are separate (see .github/workflows/binaries.yml).
set -eu
binary=$1
version=$2
outdir=$3
root=$(cd "$(dirname "$0")/../.." && pwd)
# Bundle versions are up to three integers.
short=${version%%-*}

app="$outdir/MathGUI.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$binary" "$app/Contents/MacOS/mathgui"
cp "$root/LICENSE" "$app/Contents/Resources/LICENSE.txt"
cp "$root/crates/mathgui-layout/assets/STIXTwo-OFL.txt" "$app/Contents/Resources/"

# The icon: Assets.car and MathGUI.icns, named MathGUI in the Info.plist below.
partial=$(mktemp)
xcrun actool "$root/crates/mathgui/assets/MathGUI.icon" \
    --compile "$app/Contents/Resources" --app-icon MathGUI --platform macosx \
    --target-device mac --minimum-deployment-target 11.0 \
    --output-partial-info-plist "$partial" > /dev/null
rm "$partial"
for file in Assets.car MathGUI.icns; do
    if [ ! -f "$app/Contents/Resources/$file" ]; then
        echo "actool wrote no $file (it needs Xcode 26 or newer)" >&2
        exit 1
    fi
done

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>MathGUI</string>
    <key>CFBundleDisplayName</key>
    <string>MathGUI</string>
    <key>CFBundleIdentifier</key>
    <string>io.github.cbrnr.mathgui</string>
    <key>CFBundleExecutable</key>
    <string>mathgui</string>
    <key>CFBundleIconFile</key>
    <string>MathGUI</string>
    <key>CFBundleIconName</key>
    <string>MathGUI</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleShortVersionString</key>
    <string>$short</string>
    <key>CFBundleVersion</key>
    <string>$short</string>
    <key>NSHumanReadableCopyright</key>
    <string>© MathGUI developers</string>
    <key>LSMinimumSystemVersion</key>
    <string>11.0</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.productivity</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>UTExportedTypeDeclarations</key>
    <array>
        <dict>
            <key>UTTypeIdentifier</key>
            <string>io.github.cbrnr.mathgui.worksheet</string>
            <key>UTTypeDescription</key>
            <string>MathGUI Worksheet</string>
            <key>UTTypeConformsTo</key>
            <array>
                <string>public.utf8-plain-text</string>
            </array>
            <key>UTTypeTagSpecification</key>
            <dict>
                <key>public.filename-extension</key>
                <array>
                    <string>mgw</string>
                </array>
            </dict>
        </dict>
    </array>
    <key>CFBundleDocumentTypes</key>
    <array>
        <dict>
            <key>CFBundleTypeName</key>
            <string>MathGUI Worksheet</string>
            <key>CFBundleTypeRole</key>
            <string>Editor</string>
            <key>LSHandlerRank</key>
            <string>Owner</string>
            <key>LSItemContentTypes</key>
            <array>
                <string>io.github.cbrnr.mathgui.worksheet</string>
            </array>
        </dict>
    </array>
</dict>
</plist>
PLIST
plutil -lint "$app/Contents/Info.plist" > /dev/null
echo "$app"
