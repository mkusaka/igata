#include "abi.h"

static struct Pair object;
static unsigned live;
static unsigned char bytes[8];
static const char greet[] = "igata";
unsigned pair_size(void) { return sizeof(struct Pair); }
unsigned pair_alignment(void) { return _Alignof(struct Pair); }
unsigned pair_right_offset(void) { return __builtin_offsetof(struct Pair, right); }
struct Pair *pair_make(unsigned left, unsigned tag, unsigned right) {
    if (live || tag > 255) return 0;
    live = 1;
    object.left = left;
    object.tag = (unsigned char)tag;
    object.right = right;
    return &object;
}
void pair_release(struct Pair *pair) {
    if (pair == &object) live = 0;
}
unsigned pair_sum(const struct Pair *pair) {
    return pair->left + pair->tag + pair->right;
}
unsigned pair_live(void) { return live; }
const char *message(unsigned allow) { return allow ? greet : 0; }
unsigned char *buffer(void) { return bytes; }
unsigned buffer_sum(void) {
    unsigned sum = 0;
    for (unsigned i = 0; i < sizeof(bytes); ++i) sum += bytes[i];
    return sum;
}
static int guest_plus_one(int value) { return (int)((unsigned)value + 1u); }
unsigned guest_callback_slot(void) { return (unsigned)(unsigned long)&guest_plus_one; }
int call_callback(int (*callback)(int), int value) { return callback(value); }
static int guest_constant(void) { return 17; }
AbiCallback maybe_callback(unsigned allow) { return allow ? guest_plus_one : 0; }
int (*direct_callback(void))(int) { return guest_plus_one; }
int (*zero_callback(void))(void) { return guest_constant; }
int call_alias(AbiCallback callback, int value) { return callback(value); }
int call_zero(int (*callback)(void)) { return callback(); }
double unsupported_callback(double (*callback)(double), double value) { return callback(value); }
unsigned sum_array(const unsigned char (*values)[8]) {
    unsigned sum = 0;
    for (unsigned i = 0; i < 8; ++i) sum += (*values)[i];
    return sum;
}
int unsupported_qualified(int (*const callback)(int), int value) { return callback(value); }
int unsupported_complex(int (*callback)(int (*)(int))) { return callback(guest_plus_one); }
