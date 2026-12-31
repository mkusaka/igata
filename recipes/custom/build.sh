#!/bin/sh
set -eu
: "${CC:?recipe must supply the compiler}"
: "${IGATA_WASM:?recipe must supply guest output}"
case "$("$CC" --version | head -n 1)" in
    'clang version 23.1.6-wasi-sdk ('*'5b10d2d74929eae78912771222c9855af97496f4)'*) ;;
    *) echo 'Recipe requires WASI SDK 35.0 clang 23.1.6' >&2; exit 2 ;;
esac
"$CC" --target=wasm32-wasip1 -O2 -nostdlib -Wl,--no-entry -Wl,--strip-all \
    -Wl,--export=custom_mix guest.c -o "$IGATA_WASM"
