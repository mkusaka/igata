#!/usr/bin/env bash
set -euo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
bin=${IGATA_BIN:-"$repo/target/debug/igata"}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
"$bin" compile "$repo/scripts/workloads/duckdb-constructor-host.wat" --jobs 1 -o "$work/guest"
mkdir -p "$work/guest/tests"
cp "$repo/scripts/workloads/"{duckdb-constructor-host-tests.rs,duckdb-init-host.rs,duckdb-loader-host.rs,duckdb-table-fixture.rs} "$work/guest/tests/"
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 "${CARGO:-cargo}" test \
    --offline -j1 --manifest-path "$work/guest/Cargo.toml" --test duckdb-constructor-host-tests
