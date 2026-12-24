#!/bin/sh
# Builds inky_cal for the Raspberry Pi (Zero 2 W, 3, 4 or 5) on a Mac.
#
# The TLS library includes C code. Apple's clang can compile it for Linux, but
# Apple's ar cannot package it, so this uses the one from Rust's llvm-tools.
set -eu
cd "$(dirname "$0")/.."

target=armv7-unknown-linux-musleabihf
host=$(rustc -vV | sed -n 's/^host: //p')
ar=${LLVM_AR:-$(rustc --print sysroot)/lib/rustlib/$host/bin/llvm-ar}
if [ ! -x "$ar" ]; then
    echo "llvm-ar is missing. Install it with: rustup component add llvm-tools" >&2
    exit 1
fi

export CC_armv7_unknown_linux_musleabihf=clang
# With __musl__ defined, clang looks for a C library that is not installed.
export CFLAGS_armv7_unknown_linux_musleabihf=-U__musl__
export AR_armv7_unknown_linux_musleabihf="$ar"
cargo build --release -p inky_cal --target "$target"
echo "Built target/$target/release/inky_cal"
