struct Pair {
    unsigned left;
    unsigned char tag;
    unsigned right;
};
unsigned pair_size(void);
unsigned pair_alignment(void);
unsigned pair_right_offset(void);
struct Pair *pair_make(unsigned left, unsigned tag, unsigned right);
void pair_release(struct Pair *pair);
unsigned pair_sum(const struct Pair *pair);
unsigned pair_live(void);
const char *message(unsigned allow);
unsigned char *buffer(void);
unsigned buffer_sum(void);
int call_callback(int (*callback)(int), int value);
unsigned guest_callback_slot(void);
