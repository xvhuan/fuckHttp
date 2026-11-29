#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
includes="$CARGO_TARGET_DIR/mingw-includes"
mkdir -p "$includes"
ln -sfn "$(x86_64-w64-mingw32-gcc -print-sysroot)/usr/x86_64-w64-mingw32/include/windows.h" "$includes/Windows.h"
export CFLAGS_x86_64_pc_windows_gnu="-I$includes -DUNICODE ${CFLAGS_x86_64_pc_windows_gnu:-}"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
cargo "${1:-build}" --locked --target x86_64-pc-windows-gnu --release "${@:2}"
