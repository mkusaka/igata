#!/usr/bin/env bash
# Pinned external artifacts live only in a temporary workspace.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
rev=28ecb9af6d2040e474a70f7cb7f43666740141fb
mode=${1:-smoke}
generation=${IGATA_WORKLOAD_GENERATION:-0}
generation_order=${IGATA_WORKLOAD_GENERATION_ORDER-filtered-first}
if [[ ${IGATA_WORKLOAD_GENERATION_ORDER+x} && $generation != paired ]]; then
    echo 'IGATA_WORKLOAD_GENERATION_ORDER requires paired generation' >&2
    exit 2
fi
case "$generation_order" in
    filtered-first|full-first) ;;
    *) echo 'Invalid paired generation order' >&2; exit 2 ;;
esac
source scripts/workloads/generation-pair.sh
measure=0
if [[ $generation == 1 || $generation == paired ]]; then
    measure=1
fi
if [[ $measure == 1 && $mode != large ]]; then
    echo 'Generation measurements require the large suite' >&2
    exit 2
fi
bin=${IGATA_BIN:-target/debug/igata}
if [[ -z ${IGATA_BIN:-} ]]; then
    if [[ $measure == 1 ]]; then
        cargo build --locked --release --bin igata >&2
        bin=${CARGO_TARGET_DIR:-target}/release/igata
    else
        cargo build --locked --bin igata
    fi
fi

fixture() {
    local url=$1 name=$2 hash=$3
    local input="$work/$name.wasm"
    if [[ -n ${IGATA_WORKLOAD_DIR:-} ]]; then
        cp "$IGATA_WORKLOAD_DIR/$name.wasm" "$input"
    elif [[ $url == https://github.com/* ]]; then
        curl -fsSL --retry 3 "$url" -o "$input"
    else
        curl --fail --silent --show-error --retry 3 \
            "https://raw.githubusercontent.com/$url" -o "$input"
    fi
    printf '%s  %s\n' "$hash" "$input" | sha256sum --check --status
}

timer=
if [[ $measure == 1 && $(uname -s) == Linux ]]; then
    timer="$work/generation-time"
    cc -std=c11 -O2 scripts/workloads/generation-time.c -o "$timer"
fi

measure_generation() {
    python3 - "$timer" "$@" <<'PYTHON'
import hashlib
import json
import os
from pathlib import Path
import platform
import subprocess
import sys
import time

timer, name, compiler, source, project, *compile_args = sys.argv[1:]
source = Path(source)
project = Path(project)
data = source.read_bytes()
if not data.startswith(b"\0asm\x01\0\0\0"):
    sys.exit(f"{name}: expected a core Wasm binary")
input_bytes = len(data)
digest = hashlib.sha256(data).hexdigest()
del data

command = [compiler, "compile", source, "-o", project, *compile_args]
if timer:
    child = subprocess.run([timer, *command], stdout=subprocess.PIPE, check=False)
    if not child.returncode:
        elapsed, peak_kib = map(int, child.stdout.split())
else:
    start = time.monotonic_ns()
    with subprocess.Popen(command, stdout=sys.stderr) as child:
        _, status, usage = os.wait4(child.pid, 0)
        child.returncode = os.waitstatus_to_exitcode(status)
    elapsed = time.monotonic_ns() - start
    peak_kib = usage.ru_maxrss // (1024 if sys.platform == "darwin" else 1)
if child.returncode:
    sys.exit(f"{name}: generation failed (status {child.returncode})")

generated_bytes = sum(path.stat().st_size for path in project.rglob("*.rs") if path.is_file())
record = {
    "workload": name,
    "arch": platform.machine(),
    "os": platform.system(),
    "compile_args": compile_args,
    "input_wasm_bytes": input_bytes,
    "input_wasm_sha256": digest,
    "generated_rs_bytes": generated_bytes,
    "rust_bytes_per_wasm_byte": round(generated_bytes / input_bytes, 3),
    "generate": {
        "ms": round(elapsed / 1e6, 3),
        "peak_kib": peak_kib,
        "wasm_mb_per_s": round(input_bytes * 1000 / elapsed, 6),
        "peak_rss_per_wasm_byte": round(peak_kib * 1024 / input_bytes, 3),
    },
}
if os.environ.get("IGATA_WORKLOAD_GENERATION") == "paired":
    record["scope"] = "entry-filtered" if "--entry" in compile_args else "full-module"
print(json.dumps(record, sort_keys=True), flush=True)
PYTHON
}

test_guest() {
    local name=$1 harness=$2
    local project="$work/$name"
    shift 2
    if [[ $measure == 1 ]]; then
        if [[ $generation == paired ]]; then
            measure_generation_pair "$generation_order" "$name" "$bin" "$work/$name.wasm" "$project" "$@" || return
        else
            measure_generation "$name" "$bin" "$work/$name.wasm" "$project" "$@" || return
        fi
        return
    fi
    "$bin" compile "$work/$name.wasm" -o "$project" "$@"
    mkdir -p "$project/tests"
    cp "scripts/workloads/$harness.rs" "$project/tests/workload.rs"
    if [[ $harness == database ]]; then
        local cases="$project/tests"
        if [[ -n ${IGATA_SQLITE_CASES:-} ]]; then
            cp "$IGATA_SQLITE_CASES/select1.test" "$IGATA_SQLITE_CASES/logic.test" "$cases/"
        else
            curl -fsSL --retry 3 https://raw.githubusercontent.com/sqlite/sqlite/3cd92ce875fd4e5601e535c35fef33494a6684e3/test/select1.test -o "$cases/select1.test"
            curl -fsSL --retry 3 https://raw.githubusercontent.com/duckdb/sqllogictest/42dfb23fd8476aa2c04a0fa1cdf15114ac83320b/test/select1.test -o "$cases/logic.test"
        fi
        printf '%s  %s\n' d4d18eee37ac4bfbb8240ef59cc4c6b55db78655488da4eb4640ed497485713f "$cases/select1.test" | sha256sum --check --status
        printf '%s  %s\n' e93b83d64d06f78aee0e690455b6c604e86ad9a339f77d927a782cefb6b0e1d5 "$cases/logic.test" | sha256sum --check --status
        python3 scripts/workloads/sqlite_cases.py "$cases"
    fi
    printf 'Testing %s\n' "$name"
    local flags=()
    if [[ ${RUSTUP_TOOLCHAIN:-} == ohm* ]]; then
        flags=(-Zohm-defaults=no)
    fi
    IGATA_CASE=$name CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 \
        cargo "${flags[@]}" test --offline -j1 --manifest-path "$project/Cargo.toml" --test workload
}

checkout_source() {
    local dir=$1 repo=$2 rev=$3
    git init -q "$dir"
    git -C "$dir" fetch --quiet --no-tags --depth=1 "https://github.com/$repo.git" "$rev"
    test "$(git -C "$dir" rev-parse FETCH_HEAD)" = "$rev"
    git -C "$dir" checkout --quiet --detach "$rev"
}

png_guest() {
    : "${WASI_SDK_PATH:?set WASI_SDK_PATH to a WASI SDK root}"
    local png="$work/libpng" z="$work/zlib"
    checkout_source "$png" pnggroup/libpng cd952f49f95bb27154ae77dbb103032d95f6e580
    checkout_source "$z" madler/zlib 51b7f2abdade71cd9bb0e7a373ef2610ec6f9daf
    # Use the classic memory reader without stdio or setjmp recovery.
    sed -E '/^#define PNG_(CONSOLE_IO|STDIO|SETJMP|SIMPLIFIED_[A-Z_]+)_SUPPORTED/d' \
        "$png/scripts/pnglibconf.h.prebuilt" > "$png/pnglibconf.h"
    "$WASI_SDK_PATH/bin/clang" --target=wasm32-wasip1 -mexec-model=reactor -Oz \
        -ffunction-sections -fdata-sections -Wl,--gc-sections -Wl,--strip-all \
        "-ffile-prefix-map=$work=." -DZ_SOLO -I"$png" -I"$z" scripts/workloads/png.c \
        "$png"/png{,error,get,mem,pread,read,rio,rtran,rutil,set,trans}.c \
        "$z"/{adler32,crc32,inffast,inflate,inftrees,zutil}.c -lm \
        -Wl,--export=png_input -Wl,--export=png_decode -o "$work/png.wasm"
    test_guest png png --split-crates 12 --entry _initialize --entry png_input --entry png_decode
}

case $mode in
    png) png_guest ;;
    smoke)
        fixture "wasm3/wasm3/$rev/test/wasi/coremark/coremark-minimal.wasm" coremark-minimal \
            3de536ce33ccbfd66b9d935186f1210bb02fed9f04433b637c94103e35d4242f
        node scripts/workloads/check-coremark.cjs "$work/coremark-minimal.wasm"
        test_guest coremark-minimal coremark
        fixture "wasm3/wasm3/$rev/test/wasi/mal/mal.wasm" mal \
            4032038a7929899a22596f9ec919c1b05fdc0bda0e832a890b8a4bda3f35b6b6
        test_guest mal mal
        fixture "wasm3/wasm3/$rev/test/wasi/coremark/coremark.wasm" coremark \
            97dbf73f3da4c9d836ce1354f28ec8cb53b4fd63c0fad5ae3f4955de9ea246f6
        test_guest coremark wasi --split-crates 8
        fixture "wasm3/wasm3/$rev/test/wasi/simple/test-opt.wasm" test-opt \
            af36a334f5df8456eaf9aa96adb07ce6d20e2a9a125c2d6362af5bfad3c3443a
        test_guest test-opt wasi --split-crates 8
        ;;
    large)
        fixture 'hd3a/micropython-wasm/1e8d43d77f0e1d87c55d3866ddebaa7dab5eec0a/micropython.wasm' mpy \
            f87a79764e62a074a93660cf11a4de2be58354c900e1846b35fb61e7e89ad7b4
        test_guest mpy mpy --entry mp_sched_keyboard_interrupt --entry mp_hal_get_interrupt_char \
            --entry emscripten_stack_init --entry emscripten_stack_get_current \
            --entry _emscripten_stack_alloc --entry _emscripten_stack_restore
        fixture 'fastschema/qjs/ca64ad916d18f9733fb692e6b1b068749617ecf1/qjs.wasm' qjs \
            49ed7bdb93ea742dc492f46469159c05e7f7db78a603ed29e9bcb7fab87aada2
        test_guest qjs qjs --entry JS_NewNull --entry JS_NewUndefined --entry QJS_IsUndefined \
            --entry QJS_IsNull --entry QJS_IsNumber --entry QJS_IsBool --entry QJS_NewInt32 \
            --entry QJS_NewFloat64 --entry QJS_NewBool
        fixture 'goccy/go-graphviz/76e04975df88d41930377420c9a3170ef0031379/internal/wasm/graphviz.wasm' graphviz \
            7cc5b0a5f176aeaa69760ed5dc3282ceda2b1b04229b22de77bb0a5eab45578e
        test_guest graphviz graphviz --entry line_intersect --entry color_rgb_init --entry RGB2XYZ
        fixture 'sqlite/sqlite-wasm/9b0bc77e6f9f8bc432a44967cfad72c1a9ffe064/src/bin/sqlite3.wasm' sqlite3 \
            179b9ead9276152427a51ff88a9e670fb35a13ff432713f9fdf0a4788ecdb3b5
        test_guest sqlite3 sqlite --entry sqlite3_libversion_number --entry sqlite3_stricmp \
            --entry sqlite3_keyword_check
        fixture 'wapm-packages/lua/15bb0e8eff2f598cc2e066e9ea71ee1fcba7d1ca/lua.wasm' lua \
            9234df235b3a8dd74a28a3c0443dd18128037bed13e01bb6667736cb8e74ebf8
        test_guest lua lua --entry _llvm_bswap_i32 --entry _memcpy --entry _memset
        ;;
    inflate)
        fixture 'gildas-lormeau/zlib-streams/3d1a797bee2ade58c141ce13ab6acb81f9d4d904/dist/zlib-streams.wasm' zlib \
            46f729acd6190568922be4b5be49c5fec73027b3064921908fe587536d8b91c8
        test_guest zlib zlib --split-crates 12 --entry _initialize --entry malloc --entry inflate_new \
            --entry inflate_init --entry inflate_process --entry inflate_end --entry inflate_last_consumed
        ;;
    javascript)
        fixture 'fastschema/qjs/ca64ad916d18f9733fb692e6b1b068749617ecf1/qjs.wasm' qjs \
            49ed7bdb93ea742dc492f46469159c05e7f7db78a603ed29e9bcb7fab87aada2
        node scripts/workloads/check-javascript.cjs "$work/qjs.wasm"
        test_guest qjs javascript --split-crates 192
        ;;
    micropython)
        fixture 'simonw/micropython-wasm/5e79a4f2443a257d2ae38da957d1f99f54650efd/micropython_wasm/artifacts/micropython-wasi.wasm' micropython \
            1c054a4d21d4a6589bc568821ebf562889988ddaaf8a17a2e2985a56cf228051
        test_guest micropython micropython --entry _start --split-crates 128
        ;;
    database)
        fixture 'sqlite/sqlite-wasm/9b0bc77e6f9f8bc432a44967cfad72c1a9ffe064/src/bin/sqlite3.wasm' sqlite3 \
            179b9ead9276152427a51ff88a9e670fb35a13ff432713f9fdf0a4788ecdb3b5
        test_guest sqlite3 database --split-crates 140 --split 14 --entry __wasm_call_ctors \
            --entry sqlite3_initialize --entry sqlite3_malloc --entry sqlite3_free --entry sqlite3_open \
            --entry sqlite3_close_v2 --entry sqlite3_exec --entry sqlite3_prepare_v2 --entry sqlite3_step \
            --entry sqlite3_finalize --entry sqlite3_column_int64 --entry sqlite3_errmsg \
            --entry sqlite3_column_count --entry sqlite3_column_text --entry sqlite3_column_bytes
        ;;
    cpython)
        if [[ -n ${IGATA_WORKLOAD_DIR:-} ]]; then
            cp "$IGATA_WORKLOAD_DIR/cpython.wasm" "$work/cpython.wasm"
        else
            curl -fsSL --retry 3 https://registry.npmjs.org/pyodide/-/pyodide-0.27.7.tgz -o "$work/python.tgz"
            echo "89d5d952675eb08e11286e52c7238f1248ce71726e896db9703e73bef23dc343  $work/python.tgz" | sha256sum -c -
            tar -xOzf "$work/python.tgz" package/pyodide.asm.wasm > "$work/cpython.wasm"
        fi
        echo "a50dd1843f805a0b7c45b61037ee0d7b26dfe85efe0e18ef95a34ad24e401f5f  $work/cpython.wasm" | sha256sum -c -
        test_guest cpython cpython --split 32 --split-crates 12 --entry _PyUnicode_IsAlpha \
            --entry _PyUnicode_ToNumeric --entry _PyUnicode_ToDecimalDigit --entry _PyUnicode_IsWhitespace \
            --entry _PyUnicode_IsXidStart --entry _PyUnicode_IsXidContinue --entry _PyUnicode_ToUppercase
        ;;
    googlesql)
        fixture 'https://github.com/goccy/googlesql-wasm/releases/download/v0.5.0/googlesql.wasm' googlesql \
            f2a0035e6937f7553ebc5924827272b54eb054d923f75ffb6099965ba9ac307c
        test_guest googlesql googlesql --entry wasm_alloc --entry wasm_free --split-crates 16 --split 20
        ;;
    sdk)
        : "${WASI_SDK_PATH:?set WASI_SDK_PATH to a WASI SDK root}"
        for recipe in zlib lua sqlite; do
            "$bin" test "recipes/$recipe/igata.toml"
        done
        png_guest
        ;;
    *) echo 'usage: bash scripts/workloads.sh [smoke|large|inflate|javascript|micropython|database|cpython|googlesql|png|sdk]' >&2; exit 2 ;;
esac
