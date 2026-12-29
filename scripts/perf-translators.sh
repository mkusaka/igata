#!/usr/bin/env bash
# External comparison only. Compiler and generated Igata guests need neither tool.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
unset CARGO_TARGET_DIR
if [[ -z ${IGATA_BIN:-} ]]; then
    cargo build --locked --offline -j1 --bin igata
fi
tool=${IGATA_BIN:-target/debug/igata}
for suite in passes contiguous; do
    wasm="$work/$suite.wasm"
    "${WAT2WASM:-wat2wasm}" --enable-tail-call "tests/fixtures/$suite.wat" -o "$wasm"
    output="$work/igata-$suite"
    "$tool" compile "$wasm" -o "$output"
    cp "tests/fixtures/$suite.in" "$output/src/main.rs"
    reference="$work/external-$suite"
    mkdir -p "$reference/src"
    "${WASM2RS:-wasm2rs}" "$wasm" "$reference/src/lib.rs"
    # Use the same runner and inputs, adapting only VM construction and calls.
    printf '[package]\nname = "external"\nversion = "0.0.0"\nedition = "2024"\n[workspace]\n' >"$reference/Cargo.toml"
    {
        echo "use std::{hint::black_box, time::Instant};"
        echo 'fn main() {'
        if [[ $suite == passes ]]; then
            sed -n '/^    let n =/,$p' tests/fixtures/passes.in | sed '/let got = vm.invoke/c\
            let f = match name { "tail"=>external::func0, "scan"=>external::func1, "arith"=>external::func2, _=>unreachable!() };\
            let got = [f(args[0] as i32,args[1] as i32) as u32 as u64];'
        else
            echo '    let mut vm = external::Instance::new();'
            sed -n '/^    for name in/,$p' tests/fixtures/contiguous.in | sed \
                -e 's/vm\.rt\.memory/vm.memory()/g' -e 's/assert_eq!(vm.memory(), expected)/assert_eq!(*vm.memory(), expected)/' \
                -e '/let actual = black_box/c\
            let f = match name { "copy"=>external::Instance::func0, "fill"=>external::Instance::func1, "sum"=>external::Instance::func2, _=>unreachable!() };\
            let [a,b,c,d] = black_box(args).map(|v| v as i32);\
            let actual = [f(black_box(\&mut vm),a,b,c,d) as u32 as u64];'
        fi
    } >"$reference/src/main.rs"
    for dir in "$output" "$reference"; do
        cargo build --release --offline --quiet -j1 --manifest-path "$dir/Cargo.toml"
    done
    for round in 1 2 3; do
        order=(igata external)
        if [[ $round == 2 ]]; then order=(external igata); fi
        for translator in "${order[@]}"; do
            echo "$suite $round $translator"
            if [[ $translator == igata ]]; then exe="$output/target/release/igata-guest"
            else exe="$reference/target/release/external"; fi
            "$exe" | tee "$work/$translator.log"
            awk '/checksum/ {print $1,$NF}' "$work/$translator.log" >"$work/$translator.sum"
            test "$(wc -l <"$work/$translator.sum")" -eq 3
        done
        diff -u "$work/igata.sum" "$work/external.sum"
    done
done
