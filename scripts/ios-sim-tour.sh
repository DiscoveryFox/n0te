#!/usr/bin/env bash
# Runs the iPad app in an iPad simulator and takes screenshots while it walks through itself
# (macOS with Xcode; CI does this on every push, see .github/workflows/ci.yml):
#
#   scripts/build-ios.sh sim
#   scripts/ios-sim-tour.sh target/ios/sim/Payload/n0te.app ios-shots
#
# The app runs with N0TE_TOUR=1 (crates/desktop/src/tour.rs): the demo notebook, pen and
# highlighter strokes, the settings, an invite link, the import list, a PDF imported from the
# app's Documents (put there first: pdfium.framework loads). Then an invite link is opened from
# outside (`simctl openurl`: the app delegate gets it). Every few seconds a screenshot; the app's
# log, the sync service's log and any crash report land in <out-dir> too.
set -euo pipefail
app="${1:?n0te.app}"
out="${2:?out dir}"
mkdir -p "$out"
bundle="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$app/Info.plist")"

pick() { python3 -I -c "$1"; }
# The newest iOS runtime and an iPad it supports (an iPad Air, else an iPad Pro, else any iPad).
read -r runtime devtype < <(xcrun simctl list runtimes -j | pick 'import json,sys
r=[x for x in json.load(sys.stdin)["runtimes"] if x.get("platform")=="iOS" and x.get("isAvailable")]
r.sort(key=lambda x:[int(p) for p in x["version"].split(".")])
rt=r[-1]
d=[x for x in rt.get("supportedDeviceTypes",[]) if x.get("productFamily")=="iPad" or x["name"].startswith("iPad")]
a=[x for x in d if "iPad Air" in x["name"]] or [x for x in d if "iPad Pro" in x["name"]] or d
print(rt["identifier"], a[-1]["identifier"])')
echo "== simulator: $devtype on $runtime"
udid="$(xcrun simctl create n0te-ipad "$devtype" "$runtime")"
cleanup() { xcrun simctl shutdown "$udid" >/dev/null 2>&1 || true; xcrun simctl delete "$udid" >/dev/null 2>&1 || true; }
trap cleanup EXIT
xcrun simctl boot "$udid"
xcrun simctl bootstatus "$udid" -b >/dev/null
xcrun simctl install "$udid" "$app"

# A PDF in the app's Documents ("n0te" in Files): the tour imports it.
data="$(xcrun simctl get_app_container "$udid" "$bundle" data)"
mkdir -p "$data/Documents"
python3 -I - "$data/Documents/Skript.pdf" <<'PY'
import sys
objs = [
    b"<< /Type /Catalog /Pages 2 0 R >>",
    b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>",
    None,
    b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
]
text = b"BT /F1 28 Tf 72 760 Td (n0te on the iPad) Tj ET 0.84 0.1 0.13 rg 72 700 451 8 re f"
objs[3] = b"<< /Length %d >>\nstream\n" % len(text) + text + b"\nendstream"
pdf, offsets = b"%PDF-1.4\n", []
for i, o in enumerate(objs, 1):
    offsets.append(len(pdf))
    pdf += b"%d 0 obj\n" % i + o + b"\nendobj\n"
xref = len(pdf)
pdf += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objs) + 1)
pdf += b"".join(b"%010d 00000 n \n" % o for o in offsets)
pdf += b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objs) + 1, xref)
open(sys.argv[1], "wb").write(pdf)
PY

echo "== launching $bundle with the tour"
# A step every 15 s: a simulator screenshot takes several seconds on the runners.
SIMCTL_CHILD_N0TE_TOUR=1 SIMCTL_CHILD_N0TE_TOUR_STEP=15 SIMCTL_CHILD_RUST_BACKTRACE=1 xcrun simctl launch --console-pty "$udid" "$bundle" >"$out/app.log" 2>&1 &
launcher=$!
sleep 8
xcrun simctl io "$udid" screenshot "$out/shot-start.png" >/dev/null 2>&1 || echo "screenshot failed"
# One screenshot a moment after each step the app says it took (tour.rs: steps 0 to 12).
for n in 0 1 2 3 4 5 6 7 8 9 10 11 12; do
	waited=0
	until grep -aq "n0te tour: step $n:" "$out/app.log" 2>/dev/null; do
		sleep 1
		waited=$((waited + 1))
		if [[ $waited -ge 120 ]]; then
			echo "step $n didn't come"
			break
		fi
	done
	sleep 3
	xcrun simctl io "$udid" screenshot "$out/step-$n.png" >/dev/null 2>&1 || echo "screenshot $n failed"
	echo "step $n: $(grep -a "n0te tour: step $n:" "$out/app.log" | head -1)"
done
echo "== an invite link from outside"
xcrun simctl openurl "$udid" "n0te://invite/AAECAwQF-_x9" || echo "openurl failed"
sleep 4
xcrun simctl io "$udid" screenshot "$out/shot-openurl.png" >/dev/null 2>&1 || true
alive=1
xcrun simctl spawn "$udid" launchctl list 2>/dev/null | grep -q "$bundle" || alive=0
xcrun simctl terminate "$udid" "$bundle" >/dev/null 2>&1 || true
kill "$launcher" >/dev/null 2>&1 || true
cp "$data/tmp/n0te/n0te-sync.log" "$out/" 2>/dev/null || true
find ~/Library/Logs/DiagnosticReports -name 'n0te*' -newer "$app/Info.plist" -exec cp {} "$out/" \; 2>/dev/null || true
echo "== app log (tail)"
tail -40 "$out/app.log" || true
grep -h "n0te tour:" "$out/app.log" || true
if [[ $alive == 0 ]] || ls "$out"/n0te*.ips >/dev/null 2>&1; then
	echo "::error::the app ended or crashed in the simulator (see the artifact)"
	exit 1
fi
echo "== screenshots in $out"
