#!/usr/bin/env bash
set -euo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
bin=${IGATA_BIN:-"$repo/target/debug/igata"}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
"$bin" compile "$repo/scripts/workloads/duckdb-sql-host.wat" --jobs 1 --split-crates 4 --forward-invoke invoke_i --forward-invoke invoke_ii -o "$work/guest"
mkdir -p "$work/guest/tests"
cp "$repo/scripts/workloads/"{duckdb-sql-host-tests.rs,duckdb-sql-host.rs,duckdb-init-host.rs,duckdb-loader-host.rs,duckdb-table-fixture.rs} "$work/guest/tests/"
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 "${CARGO:-cargo}" test --offline -j1 --manifest-path "$work/guest/Cargo.toml" --test duckdb-sql-host-tests
