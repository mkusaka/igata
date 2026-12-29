#!/usr/bin/env bash
# Build Lua 5.4.7 and run unmodified upstream scripts using the WASI CLI.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${WASI_SDK_PATH:?set WASI_SDK_PATH to the SDK directory}"
export WASI_SDK_PATH="$(cd "$WASI_SDK_PATH" && pwd)"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
if [[ -n ${IGATA_LUA_ARCHIVE:-} ]]; then
    cp "$IGATA_LUA_ARCHIVE" "$work/lua.tgz"
else
    curl --retry 3 -fsSL https://codeload.github.com/lua/lua/tar.gz/1ab3208a1fceb12fca8f24ba57d6e13c5bff15e3 -o "$work/lua.tgz"
fi
echo "252c3ed15d755ce72461689f1401f5c0c37fe53dd09b4b75597f2e3f9b98a785  $work/lua.tgz" | sha256sum -c -
mkdir "$work/lua"
tar xzf "$work/lua.tgz" --strip-components=1 -C "$work/lua"
cp scripts/workloads/lua_wasi.c "$work/lua/"
(
cd "$work/lua"
files=()
for file in l*.c; do
    [[ $file == ltests.c ]] || files+=("$file")
done
"$WASI_SDK_PATH/bin/clang" --target=wasm32-wasip1 -Os -Wl,--strip-all \
    -Dsetlocale=igata_setlocale -DLUA_TMPNAMBUFSIZE=1 '-Dlua_tmpnam(b,e)=((e)=1)' \
    -D_WASI_EMULATED_SIGNAL -D_WASI_EMULATED_PROCESS_CLOCKS -D_WASI_EMULATED_SETJMP \
    -mllvm -wasm-enable-sjlj -fwasm-exceptions -ffile-prefix-map="$PWD"=. \
    "${files[@]}" -lwasi-emulated-signal -lwasi-emulated-process-clocks -lsetjmp -o ../lua.wasm
)
if [[ -z ${IGATA_BIN:-} ]]; then cargo build --locked --bin igata; fi
if [[ ${IGATA_LUA_PROFILE:-0} == 1 ]]; then
    bash scripts/perf-lua-profile.sh "$work/lua.wasm"
fi
"${IGATA_BIN:-target/debug/igata}" compile "$work/lua.wasm" -o "$work/guest" --split-crates 36 --split 20 --jobs 2
mkdir "$work/guest/tests"
cp scripts/workloads/lua_suite.rs "$work/lua/testes/"*.lua "$work/guest/tests/"
flags=()
if [[ ${RUSTUP_TOOLCHAIN:-} == ohm* ]]; then
    flags=(-Zohm-defaults=no)
    export RUSTFLAGS="-Zthreads=1 -Zmir-opt-level=0 -C codegen-units=1 -C link-arg=-fuse-ld=mold"
fi
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 cargo "${flags[@]}" test --offline -j"${IGATA_LARGE_JOBS:-1}" \
    --manifest-path "$work/guest/Cargo.toml" --test lua_suite -- --nocapture
