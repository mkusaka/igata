#!/bin/sh
set -eu
: "${CC:?recipe must supply the compiler}"
mkdir -p target
python3 - "$CC" <<'PYTHON'
import sys
from pathlib import Path
compiler = sys.argv[1].replace('\\', '\\\\').replace("'", "\\'")
Path('target/meson-cross.ini').write_text("[binaries]\nc = ['" + compiler + "']\n[host_machine]\nsystem = 'wasi'\ncpu_family = 'wasm32'\ncpu = 'wasm32'\nendian = 'little'\n[properties]\nneeds_exe_wrapper = true\n")
PYTHON
if test -f target/meson-input/meson-private/coredata.dat; then
    meson setup --reconfigure --cross-file target/meson-cross.ini target/meson-input .
else
    meson setup --cross-file target/meson-cross.ini target/meson-input .
fi
