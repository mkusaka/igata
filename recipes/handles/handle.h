namespace sample {
class Cell {
    unsigned value;
public:
    explicit Cell(unsigned initial) : value(initial) {}
    ~Cell() { value = 0; }
    unsigned get() const { return value; }
    void add(unsigned delta) { value += delta; }
};
}

extern "C" {
    sample::Cell *acquire(unsigned initial);
    void release(sample::Cell *ptr);
    unsigned get_value(sample::Cell *ptr);
    void increment(sample::Cell *ptr, unsigned delta);
}
