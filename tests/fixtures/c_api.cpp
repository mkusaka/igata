#include "igata.hpp"
#include <cassert>
#include <thread>
#include <chrono>

int main() {
    assert(std::string_view(igata_error(26)) == "ComponentLocked");
    assert(std::string_view(igata_error(27)) == "UnhandledSuspension");
    assert(std::string_view(igata_error(28)) == "GuestTrap");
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
    auto limits = igata_limits_default();
    limits.timeout_ms = 5000;
    limits.fuel = UINT64_MAX;
    igata::instance busy(limits);
    std::thread interrupt([&] {
        std::this_thread::sleep_for(std::chrono::milliseconds(10));
        busy.cancel();
    });
    try {
        busy.call("spin");
        assert(false);
    } catch (const std::runtime_error& e) {
        assert(std::string_view(e.what()) == "Cancelled");
    }
    interrupt.join();
    busy.reset_cancel();
    busy.set_timeout(UINT64_MAX);
    busy.set_fuel(100);
    assert(busy.call("count")[0].of.i32 == 1 && busy.fuel() < 100);
    igata::instance limited(50);
    try {
        limited.call("spin");
        assert(false);
    } catch (const std::runtime_error& e) {
        assert(std::string_view(e.what()) == "FuelExhausted");
    }
}
