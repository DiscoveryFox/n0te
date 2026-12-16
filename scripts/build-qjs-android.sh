#!/usr/bin/env bash
# Builds QuickJS-ng's `qjs` (MIT, https://github.com/quickjs-ng/quickjs) for the Android app as
# libqjs.so (an executable named like a library: Android installs it in the app's native library
# folder, the only place an app may run programs from). yt-dlp runs it for YouTube's JavaScript
# challenges (`--js-runtimes quickjs:<nativeLibraryDir>/libqjs.so`).
#
#   scripts/build-qjs-android.sh <out-jniLibs-dir> [abi...]    # default abi: arm64-v8a
#
# The source tarball is pinned and checked against its SHA-256 before it is opened; it is kept in
# third_party/quickjs-ng (not committed). To update: pick a newer tag, compare the tarball's
# sha256sum with the digest GitHub shows, change QJS_TAG and QJS_SHA256 (and core ytdlp's
# QJS_VERSION / qjs_pin for the desktop).
set -euo pipefail

QJS_TAG="v0.18.0"
QJS_SHA256="28bcd89aa3683fd2a946537e5ce3f11cc46b5cbf3383c7561aaef3df5ff9f1dd"
URL="https://github.com/quickjs-ng/quickjs/archive/refs/tags/${QJS_TAG}.tar.gz"

here="$(cd "$(dirname "$0")/.." && pwd)"
out="${1:?usage: build-qjs-android.sh <jniLibs dir> [abi...]}"
shift
abis=("$@")
[[ ${#abis[@]} -gt 0 ]] || abis=(arm64-v8a)
ndk="${ANDROID_NDK_HOME:-$HOME/Android/Sdk/ndk/27.2.12479018}"
tc="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"

src_root="$here/third_party/quickjs-ng"
src="$src_root/quickjs-${QJS_TAG#v}"
if [[ ! -f "$src/.n0te-ok" ]]; then
	work="$(mktemp -d "${TMPDIR:-/tmp}/n0te-qjs.XXXXXX")"
	trap 'rm -rf "$work"' EXIT
	curl -fsSL --retry 3 -o "$work/src.tar.gz" "$URL"
	got="$(sha256sum "$work/src.tar.gz" | cut -d' ' -f1)"
	if [[ "$got" != "$QJS_SHA256" ]]; then
		echo "quickjs-ng $QJS_TAG: SHA-256 $got, expected $QJS_SHA256" >&2
		exit 1
	fi
	rm -rf "$src"
	mkdir -p "$src_root"
	tar -xzf "$work/src.tar.gz" -C "$src_root"
	touch "$src/.n0te-ok"
fi

for abi in "${abis[@]}"; do
	case "$abi" in
		arm64-v8a) triple=aarch64-linux-android ;;
		x86_64) triple=x86_64-linux-android ;;
		*) echo "unknown ABI $abi" >&2; exit 2 ;;
	esac
	mkdir -p "$out/$abi"
	obj="$(mktemp -d "${TMPDIR:-/tmp}/n0te-qjs-$abi.XXXXXX")"
	# The CLI exactly as upstream's CMake builds qjs_exe (sources, defines), one file per job.
	files=(dtoa.c libregexp.c libunicode.c quickjs.c quickjs-libc.c gen/repl.c gen/standalone.c qjs.c)
	pids=()
	for f in "${files[@]}"; do
		"$tc/${triple}29-clang" -O2 -fPIE -D_GNU_SOURCE -DQJS_BUILD_LIBC -I"$src" -c "$src/$f" -o "$obj/$(basename "$f" .c).o" &
		pids+=($!)
	done
	for p in "${pids[@]}"; do wait "$p"; done
	"$tc/${triple}29-clang" -pie -rdynamic -o "$obj/qjs" "$obj"/*.o -lm -ldl
	"$tc/llvm-strip" --strip-all -o "$out/$abi/libqjs.so" "$obj/qjs"
	chmod 0755 "$out/$abi/libqjs.so"
	rm -rf "$obj"
done
# Its licence goes with the app (THIRD_PARTY_NOTICES.md names it).
ls -la "$out"/*/libqjs.so
