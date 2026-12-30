#!/usr/bin/env bash
# Compare release-mode canonical ABI calls with an optional baseline compiler.
set -euo pipefail
cd "$(dirname "$0")/.."
case ${1:-gc} in
    gc|async|wait) workload="scripts/workloads/component_${1:-gc}" ;;
    *) echo "expected gc, async or wait" >&2; exit 2 ;;
esac
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cargo_cmd=(cargo)
if [[ -z ${CI:-} ]]; then
    cargo_cmd+=(+ohm -Zohm-defaults=no)
fi
prepare_guest() {
    local label=$1 compiler=$2 guest="$work/$1"
    local args=(compile "$workload.wat" --profile speed -o "$guest")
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
