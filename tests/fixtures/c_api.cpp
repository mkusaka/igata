#include "igata.hpp"
#include <cassert>
#include <thread>

int main() {
    igata::instance a, b;
    assert(a.call("count")[0].of.i32 == 1);
    assert(a.call("count")[0].of.i32 == 2);
    assert(b.call("count")[0].of.i32 == 1);
    assert(a.call("set", {igata_i32(3), igata_i32(42)}).empty());
    assert(a.call("read", {igata_i32(3)})[0].of.i64 == 42);
    assert(b.call("read", {igata_i32(3)})[0].of.i64 == 0);
    assert(a.call(std::string_view("x\0z\"\\", 5))[0].of.i32 == 777);
    for (int i = 0; i < 3; ++i) {
        try {
            a.call("trap");
            assert(false);
        } catch (const std::runtime_error& e) {
            assert(std::string_view(e.what()) == "Unreachable");
        }
    }
    try {
        a.call("missing");
        assert(false);
    } catch (const std::invalid_argument&) {}
    auto update = [&] { for (int i = 0; i < 500; ++i) a.call("count"); };
    std::thread x(update), y(update);
    x.join();
    y.join();
    assert(a.call("count")[0].of.i32 == 1003);
    igata::instance limited(50);
    try {
        limited.call("spin");
        assert(false);
    } catch (const std::runtime_error& e) {
        assert(std::string_view(e.what()) == "FuelExhausted");
    }
}
