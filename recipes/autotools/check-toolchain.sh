#!/bin/sh
set -eu
: "${CC:?recipe must supply the compiler}"
: "${IGATA_WASM:?recipe must supply guest output}"
case "$("$CC" --version | head -n 1)" in
    'clang version 23.1.6-wasi-sdk ('*'5b10d2d74929eae78912771222c9855af97496f4)'*) ;;
    *) echo 'Recipe requires WASI SDK 35.0 Clang 23.1.6' >&2; exit 2 ;;
esac
test "$(autoconf --version | head -n 1)" = 'autoconf (GNU Autoconf) 2.72' || { echo 'Recipe requires Autoconf 2.72' >&2; exit 2; }
test "$(automake --version | head -n 1)" = 'automake (GNU automake) 1.17' || { echo 'Recipe requires Automake 1.17' >&2; exit 2; }
test "$(m4 --version | head -n 1)" = 'm4 (GNU M4) 1.4.19' || { echo 'Recipe requires GNU M4 1.4.19' >&2; exit 2; }
test "$(make --version | head -n 1)" = 'GNU Make 4.3' || { echo 'Recipe requires GNU Make 4.3' >&2; exit 2; }
