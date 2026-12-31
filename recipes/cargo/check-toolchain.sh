#!/bin/sh
set -eu
case "$(rustc --version)" in
    'rustc 1.101.0 '*) ;;
    *) echo 'Recipe requires pinned Rust 1.101.0' >&2; exit 2 ;;
esac
case "$(cargo --version)" in
    'cargo 1.101.0 '*) ;;
    *) echo 'Recipe requires pinned Cargo 1.101.0' >&2; exit 2 ;;
esac
