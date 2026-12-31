#!/usr/bin/env bash
# Scoped official Hosted Runner verification for two otherwise unavailable
# toolchains. Never install them globally or publish crates.
set -euo pipefail
recipe=${1:-}
case "$recipe" in autotools|bazel) ;; *) echo 'Expected autotools or bazel' >&2; exit 2 ;; esac
: "${RUNNER_TEMP:?expected a disposable runner temp directory}"
repo=$(cd "$(dirname "$0")/.." && pwd)
cd "$repo"
work="$RUNNER_TEMP/recipe-toolchains-tools-$recipe"
evidence="$RUNNER_TEMP/recipe-toolchains/$recipe"
mkdir -p "$evidence"
mkdir "$work"
mkdir "$work/prefix" "$work/downloads" "$work/sdk"
mkdir "$work/prefix/bin"
export CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
unset CARGO_TARGET_DIR CARGO_BUILD_TARGET_DIR
export RUSTUP_TOOLCHAIN=1.101.0
fetch() {
    local url=$1 sha=$2 dest=$3
    curl --fail --silent --show-error --location --retry 3 --proto '=https' --proto-redir '=https' --tlsv1.2 "$url" --output "$dest"
    printf '%s  %s\n' "$sha" "$dest" | sha256sum --check
}
fetch 'https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-35/wasi-sdk-35.0-x86_64-linux.tar.gz' \
    '92848e3c1e3ba924d88489232ab916af7e7ff143ae9dd5f0e437ee0ba4e88d72' "$work/downloads/wasi-sdk.tar.gz"
tar -xzf "$work/downloads/wasi-sdk.tar.gz" --strip-components=1 -C "$work/sdk"
export WASI_SDK_PATH="$work/sdk"
export PATH="$work/prefix/bin:$PATH"
if [[ "$recipe" == autotools ]]; then
    # Digests from official Debian .dsc Checksums-Sha256 for the GNU
    # release archives; the .dsc signatures are not independently verified.
    fetch 'https://ftp.gnu.org/gnu/m4/m4-1.4.19.tar.xz' \
        '63aede5c6d33b6d9b13511cd0be2cac046f2e70fd0a07aa9573a04a82783af96' "$work/downloads/m4-1.4.19.tar.xz"
    fetch 'https://ftp.gnu.org/gnu/autoconf/autoconf-2.72.tar.xz' \
        'ba885c1319578d6c94d46e9b0dceb4014caafe2490e437a0dbca3f270a223f5a' "$work/downloads/autoconf-2.72.tar.xz"
    fetch 'https://ftp.gnu.org/gnu/automake/automake-1.17.tar.xz' \
        '8920c1fc411e13b90bf704ef9db6f29d540e76d232cb3b2c9f4dc4cc599bd990' "$work/downloads/automake-1.17.tar.xz"
    for tool in m4-1.4.19 autoconf-2.72 automake-1.17; do
        tar -xJf "$work/downloads/$tool.tar.xz" -C "$work"
        (cd "$work/$tool"; CONFIG_SITE=/dev/null ./configure --prefix="$work/prefix"; make -j2; make install) >"$evidence/$tool.log" 2>&1 || {
            tail -100 "$evidence/$tool.log" >&2; exit 1;
        }
    done
    { m4 --version; autoconf --version; automake --version; make --version; } >"$evidence/tools.log"
else
    fetch 'https://github.com/bazelbuild/bazel/releases/download/7.6.1/bazel-7.6.1-linux-x86_64' \
        'ac6249d1192aea9feaf49dfee2ab50c38cee2454b00cf29bbec985a11795c025' "$work/prefix/bin/bazel.download"
    mv "$work/prefix/bin/bazel.download" "$work/prefix/bin/bazel"
    chmod 0755 "$work/prefix/bin/bazel"
    bazel --ignore_all_rc_files --version >"$evidence/tools.log"
fi
{ rustc --version; cargo --version; "$WASI_SDK_PATH/bin/clang" --version; } >>"$evidence/tools.log"
cat "$evidence/tools.log"
[[ "$(rustc --version)" == 'rustc 1.101.0 '* ]]
[[ "$(cargo --version)" == 'cargo 1.101.0 '* ]]
cargo build --locked --bin igata >"$evidence/compiler.log" 2>&1 || { tail -100 "$evidence/compiler.log" >&2; exit 1; }
compiler="$repo/target/debug/igata"
fixture="recipes/$recipe/igata.toml"
lock="recipes/$recipe/igata.lock"
lock_origin=committed
args=(--locked)
if [[ ! -f "$lock" ]]; then
    # The first actual build establishes the lock; it is not committed or
    # represented as an independently reproduced preexisting lock yet.
    lock_origin=generated_for_this_run
    args=()
fi
"$compiler" build "$fixture" "${args[@]}" >"$evidence/build.log" 2>&1 || { tail -100 "$evidence/build.log" >&2; exit 1; }
cp "$lock" "$evidence/igata.lock"
"$compiler" test "$fixture" --locked >"$evidence/test.log" 2>&1 || { tail -100 "$evidence/test.log" >&2; exit 1; }
"$compiler" package "$fixture" --locked >"$evidence/package.log" 2>&1 || { tail -100 "$evidence/package.log" >&2; exit 1; }
cmp "$lock" "$evidence/igata.lock"
git diff --exit-code -- "recipes/$recipe"
python3 scripts/recipe-toolchain-receipt.py --recipe "$recipe" --compiler "$compiler" --evidence "$evidence" --lock-origin "$lock_origin"
