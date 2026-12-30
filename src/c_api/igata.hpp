#pragma once
#include "igata.h"
#include <memory>
#include <stdexcept>
#include <string_view>
#include <vector>

namespace igata {
class instance {
    std::unique_ptr<wasm_instance_t, decltype(&wasm_instance_delete)> vm{nullptr, wasm_instance_delete};
    static void check(wasm_trap_t *t) {
        if (!t) return;
        const char *msg = igata_error(t->code);
        wasm_trap_delete(t);
        throw std::runtime_error(msg);
    }
    static uint64_t check_status(igata_status_t status) {
        if (status.error) throw std::runtime_error(igata_error(status.error));
        return status.value;
    }
public:
    explicit instance(uint64_t fuel = 100000000) {
        wasm_trap_t *t = nullptr;
        vm.reset(igata_instance_new(fuel, &t));
        check(t);
    }
    explicit instance(igata_limits_t limits) {
        wasm_trap_t *t = nullptr;
        vm.reset(igata_instance_with_limits(limits, &t));
        check(t);
    }
    instance(igata_limits_t limits, const std::vector<igata_host_func_t>& bindings) {
        wasm_trap_t *t = nullptr;
        vm.reset(igata_instance_with_imports(limits, bindings.data(), bindings.size(), &t));
        check(t);
    }
    wasm_instance_t *get() const { return vm.get(); }
    void cancel() const { check_status(igata_cancel(get())); }
    void reset_cancel() const { check_status(igata_reset_cancel(get())); }
    uint64_t fuel() const { return check_status(igata_fuel(get())); }
    void set_fuel(uint64_t value) const { check_status(igata_set_fuel(get(), value)); }
    void set_timeout(uint64_t ms) const { check_status(igata_set_timeout(get(), ms)); }
    std::vector<wasm_val_t> call(std::string_view name, std::vector<wasm_val_t> args = {}) {
        std::unique_ptr<wasm_func_t, decltype(&wasm_func_delete)> fn{
            igata_find(get(), name.data(), name.size()), wasm_func_delete};
        if (!fn) throw std::invalid_argument("UnknownExport");
        std::vector<wasm_val_t> values(wasm_func_result_arity(fn.get()));
        wasm_val_vec_t input{args.size(), args.data()}, output{values.size(), values.data()};
        check(wasm_func_call(fn.get(), &input, &output));
        return values;
    }
};
}
