#!/usr/bin/env bash
# Builds n0te for the iPad (n0te Tablet on iPadOS) on macOS with Xcode:
#
#   scripts/build-ios.sh          the iPad: dist/n0te-<version>-ipad.ipa
#   scripts/build-ios.sh sim      the simulator (Apple silicon): target/ios/sim/n0te.app
#
# The app is the `n0te-tablet` binary of crates/desktop built for aarch64-apple-ios, with
# packaging/ios/Info.plist, the icon (an asset catalog compiled by actool, plus plain PNGs) and
# pdfium.framework (scripts/fetch-pdfium.sh) in n0te.app/Frameworks.
#
# Signing (all optional):
#   SIGN_IDENTITY         a codesign identity ("Apple Development: …"); without one the app is
#                         signed ad hoc: AltStore, SideStore or Sideloadly sign it again with the
#                         person's own Apple ID when they install it
#   PROVISIONING_PROFILE  a .mobileprovision for SIGN_IDENTITY (with it the .ipa installs as it
#                         is, e.g. with Apple Configurator or `xcrun devicectl`)
# Other settings: PROFILE (cargo profile, default dist), BUNDLE_ID (default dev.n0bridge.n0te,
# as the Android app), BUILD_NUMBER (CFBundleVersion, default the version's numbers).
#
# Needs: Xcode (xcrun, actool, codesign), rustup targets aarch64-apple-ios /
# aarch64-apple-ios-sim. Runs on the GitHub Actions macOS runners (.github/workflows).
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"
kind="${1:-device}"
cargo="${CARGO:-cargo}"
profile="${PROFILE:-dist}"
bundle_id="${BUNDLE_ID:-dev.n0bridge.n0te}"
version="$(scripts/version.sh cargo)"
# Info.plist takes numbers and dots only: 1.0.0-alpha.1 is 1.0.0 there (the .ipa keeps its name).
numbers="${version%%[-+]*}"
build="${BUILD_NUMBER:-$numbers}"

case "$kind" in
device)
	target=aarch64-apple-ios
	sdk=iphoneos
	platform=iPhoneOS
	pdfium=ios-device-arm64
	;;
sim)
	target=aarch64-apple-ios-sim
	sdk=iphonesimulator
	platform=iPhoneSimulator
	pdfium=ios-simulator-arm64
	;;
*)
	echo "usage: scripts/build-ios.sh [device|sim]" >&2
	exit 2
	;;
esac

export IPHONEOS_DEPLOYMENT_TARGET=17.0
export SDKROOT="$(xcrun --sdk "$sdk" --show-sdk-path)"

echo "== n0te $version for $kind ($target, profile $profile)"
# typst-math: formulas set by Typst inside the app (no TeX to run on the iPad).
"$cargo" build --profile "$profile" --target "$target" -p n0te-desktop --bin n0te-tablet --features typst-math
dir="$profile"
[[ "$profile" == dev ]] && dir=debug
exe="target/$target/$dir/n0te-tablet"

scripts/fetch-pdfium.sh "$pdfium"

out="target/ios/$kind"
app="$out/Payload/n0te.app"
rm -rf "$out"
mkdir -p "$app/Frameworks"
cp "$exe" "$app/n0te-tablet"
cp -R "third_party/pdfium/$pdfium/lib/pdfium.framework" "$app/Frameworks/"
cp packaging/ios/icons/AppIcon76x76~ipad.png packaging/ios/icons/AppIcon76x76@2x~ipad.png packaging/ios/icons/AppIcon83.5x83.5@2x~ipad.png "$app/"
sed -e "s/@VERSION@/$numbers/g" -e "s/@BUILD@/$build/g" -e "s/@BUNDLE_ID@/$bundle_id/g" -e "s/@PLATFORM@/$platform/g" packaging/ios/Info.plist >"$app/Info.plist"
printf 'APPL????' >"$app/PkgInfo"

# The icon as an asset catalog (one 1024 px image; actool makes every size the iPad wants).
cat_dir="$out/catalog"
mkdir -p "$cat_dir/Assets.xcassets/AppIcon.appiconset"
cp packaging/ios/icons/AppIcon-1024.png "$cat_dir/Assets.xcassets/AppIcon.appiconset/"
cat >"$cat_dir/Assets.xcassets/Contents.json" <<'JSON'
{ "info" : { "author" : "xcode", "version" : 1 } }
JSON
cat >"$cat_dir/Assets.xcassets/AppIcon.appiconset/Contents.json" <<'JSON'
{
  "images" : [ { "filename" : "AppIcon-1024.png", "idiom" : "universal", "platform" : "ios", "size" : "1024x1024" } ],
  "info" : { "author" : "xcode", "version" : 1 }
}
JSON
if xcrun actool --compile "$app" --platform "$sdk" --minimum-deployment-target 17.0 --target-device ipad \
	--app-icon AppIcon --output-partial-info-plist "$cat_dir/partial.plist" "$cat_dir/Assets.xcassets" >"$cat_dir/actool.log" 2>&1; then
	/usr/libexec/PlistBuddy -c "Merge $cat_dir/partial.plist" "$app/Info.plist" >/dev/null 2>&1 || true
else
	echo "actool failed (the plain PNG icons stay):" >&2
	cat "$cat_dir/actool.log" >&2
fi
plutil -lint "$app/Info.plist"
plutil -convert binary1 "$app/Info.plist"

# Signing: the framework first, then the app (with the profile's entitlements, if any).
identity="${SIGN_IDENTITY:--}"
entitlements=()
if [[ -n "${PROVISIONING_PROFILE:-}" ]]; then
	cp "$PROVISIONING_PROFILE" "$app/embedded.mobileprovision"
	security cms -D -i "$PROVISIONING_PROFILE" >"$out/profile.plist"
	/usr/libexec/PlistBuddy -x -c 'Print :Entitlements' "$out/profile.plist" >"$out/entitlements.plist"
	entitlements=(--entitlements "$out/entitlements.plist")
fi
codesign --force --sign "$identity" --timestamp=none "$app/Frameworks/pdfium.framework"
# (An empty array expands only this way under `set -u` in macOS's bash 3.2.)
codesign --force --sign "$identity" --timestamp=none ${entitlements[@]+"${entitlements[@]}"} "$app"
codesign --verify --deep --strict "$app" && echo "signed: ${identity}"

if [[ "$kind" == sim ]]; then
	echo "== $out/Payload/n0te.app"
	exit 0
fi
mkdir -p dist
ipa="$root/dist/n0te-$version-ipad.ipa"
rm -f "$ipa"
(cd "$out" && zip -qry "$ipa" Payload)
echo "== ${ipa#"$root"/} ($(du -h "$ipa" | cut -f1))"
