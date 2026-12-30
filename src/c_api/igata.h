/* AOT-specific numeric subset of the WebAssembly C API. Include this header
 * with the matching static library, without another wasm.h implementation. */
#ifndef IGATA_AOT_H
#define IGATA_AOT_H
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#ifdef __cplusplus
extern "C" {
#endif

typedef struct { uint64_t value; uint32_t error; } igata_status_t;
typedef struct { uint32_t count, error; uint64_t words[64], high[64]; } igata_packet_t;
typedef struct {
    uint64_t fuel, timeout_ms;
    size_t max_stack_values;
    uint32_t max_pages, max_table, max_call_depth;
} igata_limits_t;
igata_limits_t igata_abi_defaults(void);
igata_status_t igata_abi_new(igata_limits_t);
igata_status_t igata_abi_control(uint64_t, uint32_t, uint64_t);
void igata_abi_drop(uint64_t);
igata_packet_t igata_abi_call(uint64_t, size_t, igata_packet_t);
igata_status_t igata_abi_memory(uint64_t, uint64_t, uint32_t, uint32_t, uint64_t);

typedef uint8_t wasm_valkind_t;
enum { WASM_I32, WASM_I64, WASM_F32, WASM_F64, IGATA_V128 };
typedef struct { uint64_t lo, hi; } igata_v128_t;
typedef struct {
    wasm_valkind_t kind;
    union { int32_t i32; int64_t i64; float f32; double f64; igata_v128_t v128; } of;
} wasm_val_t;
typedef struct { size_t size; wasm_val_t *data; } wasm_val_vec_t;
typedef struct { wasm_valkind_t kind; } wasm_valtype_t;
typedef struct { size_t size; wasm_valtype_t **data; } wasm_valtype_vec_t;
typedef struct {
    wasm_valtype_vec_t params, results;
    wasm_valtype_t kinds[128];
    wasm_valtype_t *refs[128];
} wasm_functype_t;
typedef struct { uint64_t id; } wasm_instance_t;
typedef struct { uint64_t id; size_t index; } wasm_func_t;
typedef wasm_func_t wasm_extern_t;
typedef struct { size_t size; wasm_extern_t **data; } wasm_extern_vec_t;
typedef struct { uint32_t code; uint8_t owned; } wasm_trap_t;
typedef struct { size_t size; char *data; } wasm_message_t;

typedef struct {
    const char *name;
    size_t len;
    const char *params;
    size_t inputs;
    const char *results;
    size_t outputs;
} igata_signature_t;
static const igata_signature_t igata_exports[] = {
/* signatures */
};
#define IGATA_EXPORT_COUNT (sizeof igata_exports / sizeof igata_exports[0])

#define IGATA_VAL(ty, field, kind_) \
    static inline wasm_val_t igata_##field(ty x) { \
        wasm_val_t v; v.kind = kind_; v.of.field = x; return v; \
    }
IGATA_VAL(int32_t, i32, WASM_I32)
IGATA_VAL(int64_t, i64, WASM_I64)
IGATA_VAL(float, f32, WASM_F32)
IGATA_VAL(double, f64, WASM_F64)
#undef IGATA_VAL
static inline wasm_val_t igata_v128(uint64_t lo, uint64_t hi) {
    wasm_val_t v; v.kind = IGATA_V128; v.of.v128.lo = lo; v.of.v128.hi = hi;
    return v;
}
#define WASM_I32_VAL(x) igata_i32(x)
#define WASM_I64_VAL(x) igata_i64(x)
#define WASM_F32_VAL(x) igata_f32(x)
#define WASM_F64_VAL(x) igata_f64(x)

static inline const char *igata_error(uint32_t code) {
    static const char *const names[] = {
        "OK", "InvalidArguments", "InvalidReference", "UnknownExport",
        "Unreachable", "IntegerDivisionByZero", "IntegerOverflow",
        "MemoryOutOfBounds", "FuelExhausted", "StackOverflow",
        "ResourceLimitExceeded", "InvalidConversionToInteger", "TableOutOfBounds",
        "DeadlineExceeded", "Cancelled", "NullReference", "ArrayOutOfBounds",
        "UnalignedAtomic", "WaitOnUnsharedMemory", "IndirectCallTypeMismatch",
        "UninitializedElement", "UnknownImport", "UncaughtException",
        "InvalidException", "HostException", "Exit"
    };
    return code < sizeof names / sizeof names[0] ? names[code] : "GuestTrap";
}
static inline wasm_trap_t *igata_trap(uint32_t code) {
    wasm_trap_t *t = (wasm_trap_t *)malloc(sizeof *t);
    static wasm_trap_t allocation_failure = {10, 0};
    if (!t) return &allocation_failure;
    t->code = code; t->owned = 1;
    return t;
}
static inline void wasm_trap_delete(wasm_trap_t *t) { if (t && t->owned) free(t); }
static inline void wasm_trap_message(const wasm_trap_t *t, wasm_message_t *out) {
    const char *text = igata_error(t->code);
    out->size = strlen(text) + 1;
    out->data = (char *)malloc(out->size);
    if (out->data) memcpy(out->data, text, out->size);
    else out->size = 0;
}
static inline void wasm_byte_vec_delete(wasm_message_t *v) {
    free(v->data); v->data = NULL; v->size = 0;
}

static inline igata_limits_t igata_limits_default(void) { return igata_abi_defaults(); }
static inline wasm_instance_t *igata_instance_with_limits(igata_limits_t limits, wasm_trap_t **trap) {
    if (trap) *trap = NULL;
    igata_status_t s = igata_abi_new(limits);
    if (s.error) { if (trap) *trap = igata_trap(s.error); return NULL; }
    wasm_instance_t *vm = (wasm_instance_t *)malloc(sizeof *vm);
    if (!vm) { igata_abi_drop(s.value); if (trap) *trap = igata_trap(10); return NULL; }
    vm->id = s.value;
    return vm;
}
static inline wasm_instance_t *igata_instance_new(uint64_t fuel, wasm_trap_t **trap) {
    igata_limits_t limits = igata_limits_default();
    limits.fuel = fuel;
    return igata_instance_with_limits(limits, trap);
}
static inline igata_status_t igata_fuel(const wasm_instance_t *vm) {
    return igata_abi_control(vm->id, 0, 0);
}
static inline igata_status_t igata_set_fuel(const wasm_instance_t *vm, uint64_t fuel) {
    return igata_abi_control(vm->id, 1, fuel);
}
static inline igata_status_t igata_set_timeout(const wasm_instance_t *vm, uint64_t ms) {
    return igata_abi_control(vm->id, 2, ms);
}
static inline igata_status_t igata_cancel(const wasm_instance_t *vm) {
    return igata_abi_control(vm->id, 3, 0);
}
static inline igata_status_t igata_reset_cancel(const wasm_instance_t *vm) {
    return igata_abi_control(vm->id, 4, 0);
}
static inline void wasm_instance_delete(wasm_instance_t *vm) {
    if (vm) { igata_abi_drop(vm->id); free(vm); }
}
static inline igata_status_t igata_memory_size(const wasm_instance_t *vm) {
    return igata_abi_memory(vm->id, 0, 0, 2, 0);
}
static inline igata_status_t igata_memory_read(const wasm_instance_t *vm, uint64_t offset, uint32_t n) {
    return igata_abi_memory(vm->id, offset, n, 0, 0);
}
static inline igata_status_t igata_memory_write(const wasm_instance_t *vm, uint64_t offset, uint32_t n, uint64_t bits) {
    return igata_abi_memory(vm->id, offset, n, 1, bits);
}
static inline void wasm_extern_vec_delete(wasm_extern_vec_t *v) {
    for (size_t i = 0; i < v->size; ++i) free(v->data[i]);
    free(v->data); v->size = 0; v->data = NULL;
}
static inline void wasm_instance_exports(const wasm_instance_t *vm, wasm_extern_vec_t *out) {
    out->size = 0;
    out->data = (wasm_extern_t **)calloc(IGATA_EXPORT_COUNT, sizeof *out->data);
    if (!out->data) return;
    for (size_t i = 0; i < IGATA_EXPORT_COUNT; ++i) {
        wasm_extern_t *f = (wasm_extern_t *)malloc(sizeof *f);
        if (!f) { wasm_extern_vec_delete(out); return; }
        f->id = vm->id; f->index = i; out->data[out->size++] = f;
    }
}
static inline wasm_func_t *wasm_extern_as_func(wasm_extern_t *f) { return f; }
static inline wasm_func_t *igata_find(const wasm_instance_t *vm, const char *name, size_t len) {
    if (!vm || !name) return NULL;
    for (size_t i = 0; i < IGATA_EXPORT_COUNT; ++i) {
        if (igata_exports[i].len == len && !memcmp(igata_exports[i].name, name, len)) {
            wasm_func_t *f = (wasm_func_t *)malloc(sizeof *f);
            if (f) { f->id = vm->id; f->index = i; }
            return f;
        }
    }
    return NULL;
}
static inline void wasm_func_delete(wasm_func_t *f) { free(f); }
static inline size_t wasm_func_param_arity(const wasm_func_t *f) { return igata_exports[f->index].inputs; }
static inline size_t wasm_func_result_arity(const wasm_func_t *f) { return igata_exports[f->index].outputs; }
static inline wasm_valkind_t wasm_valtype_kind(const wasm_valtype_t *v) { return v->kind; }
static inline wasm_functype_t *wasm_func_type(const wasm_func_t *f) {
    if (!f || f->index >= IGATA_EXPORT_COUNT) return NULL;
    const igata_signature_t *s = &igata_exports[f->index];
    wasm_functype_t *t = (wasm_functype_t *)malloc(sizeof *t);
    if (!t) return NULL;
    t->params.size = s->inputs; t->params.data = t->refs;
    t->results.size = s->outputs; t->results.data = t->refs + s->inputs;
    for (size_t i = 0; i < s->inputs + s->outputs; ++i) {
        t->kinds[i].kind = (wasm_valkind_t)(i < s->inputs ? s->params[i] : s->results[i-s->inputs]);
        t->refs[i] = &t->kinds[i];
    }
    return t;
}
static inline void wasm_functype_delete(wasm_functype_t *t) { free(t); }
static inline const wasm_valtype_vec_t *wasm_functype_params(const wasm_functype_t *t) { return &t->params; }
static inline const wasm_valtype_vec_t *wasm_functype_results(const wasm_functype_t *t) { return &t->results; }

static inline wasm_trap_t *wasm_func_call(const wasm_func_t *f, const wasm_val_vec_t *args, wasm_val_vec_t *results) {
    if (!f || f->index >= IGATA_EXPORT_COUNT || !args || !results ||
        (args->size && !args->data) || (results->size && !results->data)) return igata_trap(1);
    const igata_signature_t *s = &igata_exports[f->index];
    if (args->size != s->inputs || results->size != s->outputs) return igata_trap(1);
    igata_packet_t p;
    memset(&p, 0, sizeof p);
    p.count = (uint32_t)args->size;
    for (size_t i = 0; i < args->size; ++i) {
        const wasm_val_t *v = &args->data[i];
        if (v->kind != (wasm_valkind_t)s->params[i]) return igata_trap(1);
        switch (v->kind) {
            case WASM_I32: p.words[i] = (uint32_t)v->of.i32; break;
            case WASM_I64: p.words[i] = (uint64_t)v->of.i64; break;
            case WASM_F32: { uint32_t bits; memcpy(&bits, &v->of.f32, 4); p.words[i] = bits; break; }
            case WASM_F64: memcpy(&p.words[i], &v->of.f64, 8); break;
            case IGATA_V128: p.words[i] = v->of.v128.lo; p.high[i] = v->of.v128.hi; break;
        }
    }
    p = igata_abi_call(f->id, f->index, p);
    if (p.error) return igata_trap(p.error);
    if (p.count != results->size) return igata_trap(1);
    for (size_t i = 0; i < results->size; ++i) {
        wasm_val_t *v = &results->data[i];
        v->kind = (wasm_valkind_t)s->results[i];
        uint32_t low = (uint32_t)p.words[i];
        switch (v->kind) {
            case WASM_I32: memcpy(&v->of.i32, &low, 4); break;
            case WASM_I64: memcpy(&v->of.i64, &p.words[i], 8); break;
            case WASM_F32: memcpy(&v->of.f32, &low, 4); break;
            case WASM_F64: memcpy(&v->of.f64, &p.words[i], 8); break;
            case IGATA_V128: v->of.v128.lo = p.words[i]; v->of.v128.hi = p.high[i]; break;
        }
    }
    return NULL;
}
#ifdef __cplusplus
}
#endif
#endif
