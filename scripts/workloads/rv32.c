// Freestanding Linux test machine. Only a buffered serial console is exposed.
#include <stdint.h>
#include "default64mbdtc.h"

#define RAM_BYTES (64u * 1024 * 1024)
#define DTB_OFFSET (RAM_BYTES - 16384)
static uint8_t memory[RAM_BYTES] __attribute__((aligned(16)));
static uint8_t output[65536];
static uint32_t count;
static const char command[] = "echo IGATA-$((6*7))\nuname -s\n";
static uint32_t cursor, ready;
static uint32_t mmio_read(uint32_t addr);
static uint32_t mmio_write(uint32_t addr, uint32_t value);

#define MINI_RV32_RAM_SIZE RAM_BYTES
#define MINIRV32_IMPLEMENTATION
#define MINIRV32_HANDLE_MEM_STORE_CONTROL(addr, value) \
    do { uint32_t rc = mmio_write(addr, value); if (rc) return rc; } while (0)
#define MINIRV32_HANDLE_MEM_LOAD_CONTROL(addr, value) value = mmio_read(addr)
#include "mini-rv32ima.h"

static struct MiniRV32IMAState cpu;

static uint32_t mmio_read(uint32_t addr) {
    uint32_t input = ready && cursor < sizeof(command) - 1;
    switch (addr) {
    case 0x10000005: return 0x60 | input;
    case 0x10000000: return input ? (uint8_t)command[cursor++] : 0;
    case 0x1100bff8: return cpu.timerl;
    case 0x1100bffc: return cpu.timerh;
    default: return 0;
    }
}

static uint32_t mmio_write(uint32_t addr, uint32_t value) {
    switch (addr) {
    case 0x10000000:
        if (count < sizeof(output)) output[count++] = value;
        break;
    case 0x11004000: cpu.timermatchl = value; break;
    case 0x11004004: cpu.timermatchh = value; break;
    case 0x11100000: return value;
    }
    return 0;
}

uint8_t *ram(void) { return memory; }
uint8_t *serial(void) { return output; }
uint32_t output_size(void) { return count; }
void send_command(void) { ready = 1; }

void boot(void) {
    uint8_t *dtb = &memory[DTB_OFFSET];
    for (unsigned i = 0; i < sizeof(default64mbdtb); i++) dtb[i] = default64mbdtb[i];
    static const char args[56] = "console=ttyS0 rdinit=/bin/sh";
    for (unsigned i = 0; i < sizeof(args); i++) dtb[0xc0 + i] = args[i];
    cpu.pc = MINIRV32_RAM_IMAGE_OFFSET;
    cpu.regs[11] = MINIRV32_RAM_IMAGE_OFFSET + DTB_OFFSET;
    cpu.extraflags = 3;
}

int step(void) {
    for (int i = 0; i < 128; i++) {
        int rc = MiniRV32IMAStep(&cpu, memory, 0, 256, 1024);
        if (rc == 1) cpu.cyclel += 1024;
        else if (rc) return rc;
    }
    return 0;
}
