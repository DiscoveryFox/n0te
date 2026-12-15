#!/usr/bin/env bash
# Runs the iPad app in an iPad simulator and takes screenshots while it walks through itself
# (macOS with Xcode; CI does this on every push, see .github/workflows/ci.yml):
#
#   scripts/build-ios.sh sim
#   scripts/ios-sim-tour.sh target/ios/sim/Payload/n0te.app ios-shots [path/to/n0te-sync]
#
# With a Mac build of n0te-sync as the third argument it also checks sync between two devices:
# that n0te-sync runs as a second device (its own library), the app pairs with its pair code
# in the tour, and the app's notebooks have to arrive there.
#
# The app runs with N0TE_TOUR=1 (crates/desktop/src/tour.rs): the demo notebook, pen and
# highlighter strokes, the settings, an invite link, the import list, a PDF imported from the
# app's Documents (put there first: pdfium.framework loads). Then an invite link is opened from
# outside (`simctl openurl`: the app delegate gets it). Every few seconds a screenshot; the app's
# log, the sync service's log and any crash report land in <out-dir> too.
set -euo pipefail
app="${1:?n0te.app}"
out="${2:?out dir}"
host_sync="${3:-}"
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

# The QR scanner opens without iOS asking first (the simulator has no camera anyway).
xcrun simctl privacy "$udid" grant camera "$bundle" || true

# A second device: n0te-sync on the Mac with a library of its own, local network only.
pair=""
host_lib=""
if [[ -n "$host_sync" ]]; then
	# A short path: the service's socket lives in it (Unix sockets allow ~100 characters).
	host_lib="$(mktemp -d /tmp/n0te-host.XXXXXX)"
	N0TE_LIBRARY="$host_lib" N0TE_SYNC_LOCAL_ONLY=1 N0TE_DEVICE_NAME=Mac "$host_sync" run >"$out/host-sync.log" 2>&1 &
	host_pid=$!
	for _ in $(seq 1 60); do [[ -S "$host_lib/sync/n0te-sync.sock" ]] && break; sleep 1; done
	if [[ ! -S "$host_lib/sync/n0te-sync.sock" ]]; then
		# Without the service a command would start an engine of its own and wait for minutes.
		echo "::error::the Mac's n0te-sync didn't start"; cat "$out/host-sync.log"; exit 1
	fi
	pair="$(N0TE_LIBRARY="$host_lib" "$host_sync" pair-code | tail -1)"
	echo "== second device ready (pair code ${#pair} characters)"
fi

echo "== launching $bundle with the tour"
# A step every 15 s: a simulator screenshot takes several seconds on the runners.
SIMCTL_CHILD_N0TE_TOUR=1 SIMCTL_CHILD_N0TE_TOUR_STEP=15 SIMCTL_CHILD_RUST_BACKTRACE=1 SIMCTL_CHILD_N0TE_TOUR_PAIR="$pair" SIMCTL_CHILD_N0TE_SYNC_LOCAL_ONLY=1 \
	xcrun simctl launch --console-pty "$udid" "$bundle" >"$out/app.log" 2>&1 &
launcher=$!
sleep 8
xcrun simctl io "$udid" screenshot "$out/shot-start.png" >/dev/null 2>&1 || echo "screenshot failed"
# One screenshot a moment after each step the app says it took (tour.rs: steps 0 to 15).
for n in 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do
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
synced=1
if [[ -n "$host_sync" ]]; then
	# The app's notebooks (the demo notebook, the imported PDF) arrive on the other device.
	synced=0
	for _ in $(seq 1 90); do
		n=$(find "$host_lib/notebooks" -mindepth 1 -maxdepth 1 -type d 2>/dev/null | wc -l | tr -d ' ')
		if [[ "$n" -ge 2 ]]; then synced=1; break; fi
		sleep 2
	done
	{
		echo "paired devices on the Mac:"
		N0TE_LIBRARY="$host_lib" "$host_sync" devices || true
		echo "notebooks on the Mac: $(find "$host_lib/notebooks" -mindepth 1 -maxdepth 1 -type d 2>/dev/null | wc -l | tr -d ' ')"
		grep -a "n0te tour: paired" "$out/app.log" || echo "(the app said nothing about pairing)"
	} | tee "$out/sync-check.txt"
	kill "$host_pid" >/dev/null 2>&1 || true
fi

echo "== an invite link from outside"
xcrun simctl openurl "$udid" "n0te://invite/AAECAwQF-_x9" || echo "openurl failed"
sleep 4
xcrun simctl io "$udid" screenshot "$out/shot-openurl.png" >/dev/null 2>&1 || true
# Alive: the launcher still holds the app's console (it ends with the app), or launchd lists it.
# launchd alone missed a running app behind iOS's "Open in n0te?" prompt (the Files picker is a
# separate process in front of it).
alive=0
kill -0 "$launcher" >/dev/null 2>&1 && alive=1
xcrun simctl spawn "$udid" launchctl list 2>/dev/null | grep -q "$bundle" && alive=1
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
if [[ $synced == 0 ]]; then
	echo "::error::the app's notebooks didn't reach the second device (see sync-check.txt, host-sync.log)"
	exit 1
fi
echo "== screenshots in $out"
