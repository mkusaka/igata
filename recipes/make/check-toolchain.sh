#!/bin/sh
set -eu
: "${CC:?recipe must supply the compiler}"
: "${IGATA_WASM:?recipe must supply guest output}"
case "$(make --version | head -n 1)" in
    'GNU Make 4.4.1') ;;
    *) echo 'Recipe requires GNU Make 4.4.1' >&2; exit 2 ;;
esac
case "$("$CC" --version | head -n 1)" in
    'clang version 23.1.6-wasi-sdk ('*'5b10d2d74929eae78912771222c9855af97496f4)'*) ;;
    *) echo 'Recipe requires WASI SDK 35.0 Clang 23.1.6' >&2; exit 2 ;;
esac
