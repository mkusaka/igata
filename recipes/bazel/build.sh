#!/bin/sh
set -eu
: "${CC:?recipe must supply compiler}"
mkdir -p target/bazel-input
root="$(cd target/bazel-input && pwd)"
# The only action is a reviewed local compiler command with an explicitly
# supplied SDK path. No ambient repository download or remote executor.
bazel --ignore_all_rc_files --batch --output_user_root="$root/bazel-root" build --enable_bzlmod=false \
    --repository_disable_download --nofetch --jobs=1 --spawn_strategy=local \
    --symlink_prefix=/ --action_env=IGATA_CC="$CC" --action_env=SOURCE_DATE_EPOCH=0 //:guest
bin="$(bazel --ignore_all_rc_files --batch --output_user_root="$root/bazel-root" info --enable_bzlmod=false --repository_disable_download --nofetch --symlink_prefix=/ bazel-bin)"
cp "$bin/guest.wasm" "$root/guest.wasm"
