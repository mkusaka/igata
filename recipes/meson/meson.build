project('igata-meson-example', 'c', version: '0.1.0')
executable('guest', 'guest.c', name_suffix: 'wasm', c_args: ['--target=wasm32-wasip1', '-O2'], link_args: ['--target=wasm32-wasip1', '-nostdlib', '-Wl,--no-entry', '-Wl,--strip-all', '-Wl,--export=meson_mix'])
