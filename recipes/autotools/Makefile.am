noinst_PROGRAMS = guest
guest_SOURCES = guest.c
guest_CFLAGS = --target=wasm32-wasip1 -O2
guest_LDFLAGS = --target=wasm32-wasip1 -nostdlib -Wl,--no-entry -Wl,--strip-all -Wl,--export=autotools_mix
