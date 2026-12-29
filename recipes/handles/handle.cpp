#include "handle.h"
static Cell cell;
Cell *acquire() {
    if (cell.value) return nullptr;
    cell.value = 123;
    return &cell;
}
void release(Cell *ptr) { ptr->value = 0; }
unsigned get_value(Cell *ptr) { return ptr->get(); }
