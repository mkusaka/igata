#!/bin/sh
set -eu
: "${CC:?recipe must supply compiler}"
mkdir -p target/bazel-input
root="$(cd target/bazel-input && pwd)"
# Bazel must materialize its embedded local tools repository on the first
# run. Never permit repository downloads (including during local bootstrap),
# ambient rc files, remote executors, or external repository declarations.
# Once local bootstrap succeeds, require no-fetch for locked replay.
set -- --enable_bzlmod=false --repository_disable_download --symlink_prefix=/
if test -f "$root/local-repositories-ready"; then
    printf '%s\n' 'Bazel local repository cache replay (--nofetch; repository downloads disabled)'
    set -- "$@" --nofetch
else
    printf '%s\n' 'Bazel embedded local repository bootstrap (repository downloads disabled)'
fi
bazel --ignore_all_rc_files --batch --output_user_root="$root/bazel-root" build "$@" \
    --jobs=1 --spawn_strategy=local --action_env=IGATA_CC="$CC" --action_env=SOURCE_DATE_EPOCH=0 //:guest
bin="$(bazel --ignore_all_rc_files --batch --output_user_root="$root/bazel-root" info "$@" bazel-bin)"
# Bazel outputs may be read-only. Copy to a fresh regular file in the
# recipe-owned generated output directory and atomically replace only the
# generated guest, without changing permissions of Bazel or source trees.
tmp=$(mktemp "$root/guest.wasm.XXXXXX")
trap 'rm -f -- "$tmp"' EXIT
cp -- "$bin/guest.wasm" "$tmp"
mv -f -- "$tmp" "$root/guest.wasm"
trap - EXIT
# This marker is written only after a successful local build and copy.
: > "$root/local-repositories-ready"
