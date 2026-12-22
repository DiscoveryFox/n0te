#!/usr/bin/env bash
# Type-checks the workspace for iOS / iPadOS on Linux (no Xcode, no iOS SDK needed):
#
#   scripts/ioscheck.sh                      # the crates the iPad app is made of, device target
#   scripts/ioscheck.sh -p n0te-desktop      # one crate
#   TARGET=aarch64-apple-ios-sim scripts/ioscheck.sh
#
# `cargo check` only, never a build: C code of dependencies (ring, blake3) is compiled by clang
# against stub C headers just far enough for their build scripts to finish; nothing is linked.
# Real iPad builds (the .ipa) come from the GitHub Actions macOS runners (.github/workflows,
# scripts/build-ios.sh). Needs clang + llvm-ar and `rustup target add aarch64-apple-ios`.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
target="${TARGET:-aarch64-apple-ios}"
stub="$here/target/ioscheck/stub-sdk"
inc="$stub/usr/include"
mkdir -p "$inc"
printf '#pragma once\n#define assert(x) ((void)0)\n' > "$inc/assert.h"
printf '#pragma once\n#include <stddef.h>\nvoid *memcpy(void*,const void*,size_t);void *memset(void*,int,size_t);int memcmp(const void*,const void*,size_t);void *memmove(void*,const void*,size_t);size_t strlen(const char*);\n' > "$inc/string.h"
printf '#pragma once\n#include <stddef.h>\nvoid abort(void);void *malloc(size_t);void free(void*);\n' > "$inc/stdlib.h"
printf '#pragma once\n#define TARGET_OS_IPHONE 1\n#define TARGET_OS_IOS 1\n#define TARGET_OS_OSX 0\n#define TARGET_OS_MAC 1\n' > "$inc/TargetConditionals.h"
for h in stdio.h errno.h unistd.h fcntl.h pthread.h; do printf '#pragma once\n' > "$inc/$h"; done
t="${target//-/_}"
case $target in
	*-sim) triple=arm64-apple-ios17.0-simulator ;;
	*) triple=arm64-apple-ios17.0 ;;
esac
# cc-rs asks xcrun for the SDK unless SDKROOT names one.
export SDKROOT="$stub" IPHONEOS_DEPLOYMENT_TARGET=17.0
export "CC_$t=clang" "AR_$t=llvm-ar" "CFLAGS_$t=--target=$triple -isysroot $stub -isystem $inc"
export CARGO_TARGET_DIR="$here/target/ioscheck"
cd "$here"
args=("$@")
# The iPad build has formulas set by Typst (as scripts/build-ios.sh builds it).
[[ ${#args[@]} -eq 0 ]] && args=(-p n0te-core -p n0te-pdf -p n0te-platform -p n0te-sync -p n0te-friends -p n0te-friends-net -p n0te-desktop --features n0te-desktop/typst-math)
exec "${CARGO:-$HOME/.cargo/bin/cargo}" check --target "$target" "${args[@]}"
