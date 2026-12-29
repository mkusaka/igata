struct Cell {
    unsigned value;
    unsigned get() const { return value; }
};
extern "C" {
    Cell *acquire();
    void release(Cell *ptr);
    unsigned get_value(Cell *ptr);
}
