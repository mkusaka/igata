# The recipe supplies CC/IGATA_WASM and has already checked both tool pins.
.PHONY: guest
guest:
	"$(CC)" --target=wasm32-wasip1 -O2 -nostdlib -Wl,--no-entry -Wl,--strip-all -Wl,--export=make_mix guest.c -o "$(IGATA_WASM)"
