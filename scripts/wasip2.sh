#!/usr/bin/env bash
# Exercise a component emitted by the Rust WASI 0.2 toolchain, with all
# its canonical lowering shims, nested interface and indirect call table.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
if [[ -z ${IGATA_BIN:-} ]]; then
    cargo build --locked --features components --bin igata
fi
if [[ -n ${IGATA_WASIP2_INPUT:-} ]]; then
    cp "$IGATA_WASIP2_INPUT" "$work/command.wasm"
else
    rustc --target wasm32-wasip2 --edition=2024 -C opt-level=s tests/guests/preview2.rs -o "$work/command.wasm"
fi
printf snapshot > "$work/note"
if ! "${IGATA_BIN:-target/debug/igata}" component "$work/command.wasm" \
    --mount "note=$work/note" --scratch 4096 \
    --arg guest --arg '世界' --env IGATA_GREETING=Hello --stdin 'from stdin' \
    --hard-timeout-ms 30000 > "$work/out" 2> "$work/err"; then
    cat "$work/err" >&2
    exit 1
fi
printf 'Hello, 世界! from stdin\n' | cmp - "$work/out"
grep -Fx 'bytes=10' "$work/err"
printf snapshot | cmp - "$work/note"
echo 'WASI 0.2 command passed'
