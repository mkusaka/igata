#include "handle.h"

// Freestanding guest with a single slot, no C++ standard library required.
using sample::Cell;
alignas(Cell) static unsigned char slot[sizeof(Cell)];
static bool occupied;

void *operator new(__SIZE_TYPE__, void *storage) noexcept { return storage; }

Cell *acquire(unsigned initial) {
    if (occupied) return nullptr;
    occupied = true;
    return new (slot) Cell(initial);
}

void release(Cell *ptr) {
    ptr->~Cell();
    occupied = false;
}

unsigned get_value(Cell *ptr) { return ptr->get(); }
void increment(Cell *ptr, unsigned delta) { ptr->add(delta); }
