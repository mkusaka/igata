#!/usr/bin/env bash
# Compare release-mode canonical ABI calls with an optional baseline compiler.
set -euo pipefail
cd "$(dirname "$0")/.."
case ${1:-gc} in
    gc|async|wait|channels|roots|endpoints|memory|text|lift) workload="scripts/workloads/component_${1:-gc}" ;;
    *) echo "expected gc, async, wait, channels, roots, endpoints, memory, text or lift" >&2; exit 2 ;;
esac
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cargo_cmd=(cargo)
if [[ -z ${CI:-} ]]; then
    cargo_cmd+=(+ohm -Zohm-defaults=no)
fi
source_file="$workload.wat"
if [[ ${1:-gc} == lift ]]; then
    source_file="scripts/workloads/component_text.wat"
elif [[ ${1:-gc} == channels ]]; then
    source_file="$work/channels.wat"
    {
        echo '(component'
        for ((i=0; i<512; i++)); do
            printf '  (type $t%d (stream (flags "flag%d")))\n' "$i" "$i"
            printf '  (core func (canon stream.new $t%d))\n' "$i"
        done
        echo '  (type $t (stream u32))'
        echo '  (core func $drop (canon stream.drop-readable $t))'
        echo '  (func (export "take") (param "input" $t) (canon lift (core func $drop))))'
    } > "$source_file"
elif [[ ${1:-gc} == roots || ${1:-gc} == endpoints ]]; then
    source_file="$work/$1.wat"
    {
        echo '(component (component $node'
        if [[ $1 == endpoints ]]; then
            echo '  (type $t (stream u32))'
            echo '  (core func $drop (canon stream.drop-readable $t))'
            echo '  (func (export "take") (param "input" $t) (canon lift (core func $drop))))'
        else
            echo '  (core func $inc (canon backpressure.inc))'
            echo '  (core func $dec (canon backpressure.dec))'
            echo '  (func (export "hold") (canon lift (core func $inc)))'
            echo '  (func (export "resume") async (canon lift (core func $dec))))'
        fi
        for ((i=0; i<512; i++)); do
            printf '  (instance $n%d (instantiate $node))\n' "$i"
            printf '  (export "node%d" (instance $n%d))\n' "$i" "$i"
        done
        echo ')'
    } > "$source_file"
fi
prepare_guest() {
    local label=$1 compiler=$2 guest="$work/$1"
    local args=(compile "$source_file" --profile speed -o "$guest")
    if [[ -n $compiler ]]; then
        "$compiler" "${args[@]}"
    else
        "${cargo_cmd[@]}" run --quiet --locked --features components --bin igata -- "${args[@]}"
    fi
    cp "$workload.rs" "$guest/src/main.rs"
    "${cargo_cmd[@]}" build --quiet --offline --release --manifest-path "$guest/Cargo.toml" \
        --target-dir "$guest/target"
}
prepare_guest candidate "${IGATA_BIN:-}"
order=(candidate)
if [[ -n ${IGATA_BASE:-} ]]; then
    prepare_guest baseline "$IGATA_BASE"
    order=(baseline candidate candidate baseline)
fi
for label in "${order[@]}"; do
    guest="$work/$label"
    "${cargo_cmd[@]}" run --quiet --offline --release --manifest-path "$guest/Cargo.toml" \
        --target-dir "$guest/target" -- "$label"
done
