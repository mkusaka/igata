/* AOT-specific numeric subset of the WebAssembly C API. Include this header
 * with the matching static library, without another wasm.h implementation. */
#ifndef IGATA_AOT_H
#define IGATA_AOT_H
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#ifdef __cplusplus
extern "C" {
#endif

typedef struct { uint64_t value; uint32_t error; } igata_status_t;
#define IGATA_PACKET_SLOTS /* slots */
typedef struct {
    uint32_t count, error;
    uint64_t tag;
    uint32_t tag_index;
    uint64_t words[IGATA_PACKET_SLOTS], high[IGATA_PACKET_SLOTS];
} igata_packet_t;
typedef struct {
    uint64_t fuel, timeout_ms;
    size_t max_stack_values;
    uint32_t max_pages, max_table, max_call_depth;
} igata_limits_t;
igata_limits_t igata_abi_defaults(void);
typedef igata_packet_t (*igata_dispatch_t)(uintptr_t, uintptr_t, uint64_t, size_t, igata_packet_t);
igata_status_t igata_abi_new(igata_limits_t, uintptr_t, igata_dispatch_t, uintptr_t);
igata_status_t igata_abi_control(uint64_t, uint32_t, uint64_t);
void igata_abi_drop(uint64_t);
typedef void (*igata_trace_callback_t)(uintptr_t, uintptr_t, uint32_t, size_t, size_t);
igata_packet_t igata_abi_call(uint64_t, size_t, igata_packet_t, uintptr_t, uintptr_t, igata_trace_callback_t);
igata_status_t igata_abi_memory(uint64_t, size_t, uint64_t, uint32_t, uint32_t, uint64_t);
typedef struct { uint64_t lo, hi; uint32_t error; } igata_words_t;
igata_status_t igata_abi_memory_new(uint32_t, uint32_t, uint32_t, uint32_t, uint32_t);
igata_status_t igata_abi_memory_control(uint64_t, uint32_t, uint32_t);
igata_status_t igata_abi_identity(void);
igata_status_t igata_abi_dynamic_type(uint64_t, uint64_t);
igata_words_t igata_abi_table(uint64_t, uint32_t, uint32_t, uint64_t, uint64_t);
igata_words_t igata_abi_global(uint64_t, uint32_t, uint64_t, uint64_t);
igata_words_t igata_abi_resource(uint64_t, size_t, uint32_t, uint64_t, uint64_t);
uint8_t *igata_abi_data(uint64_t, size_t);

typedef uint8_t wasm_valkind_t;
enum { WASM_I32, WASM_I64, WASM_F32, WASM_F64, IGATA_V128, WASM_EXTERNREF = 128, WASM_FUNCREF };
typedef uint8_t wasm_externkind_t;
enum { WASM_EXTERN_FUNC, WASM_EXTERN_GLOBAL, WASM_EXTERN_TABLE, WASM_EXTERN_MEMORY, WASM_EXTERN_TAG };
typedef uint8_t wasm_mutability_t;
enum { WASM_CONST, WASM_VAR };
typedef struct { uint32_t min, max; } wasm_limits_t;
static const uint32_t wasm_limits_max_default = UINT32_MAX;
typedef struct igata_handle wasm_ref_t;
typedef struct { uint64_t lo, hi; } igata_v128_t;
typedef struct {
    wasm_valkind_t kind;
    union { int32_t i32; int64_t i64; float f32; double f64; igata_v128_t v128; wasm_ref_t *ref; } of;
} wasm_val_t;
typedef struct { size_t size; wasm_val_t *data; } wasm_val_vec_t;
typedef struct { wasm_valkind_t kind; } wasm_valtype_t;
typedef struct { size_t size; wasm_valtype_t **data; } wasm_valtype_vec_t;
typedef struct igata_type {
    wasm_externkind_t kind;
    wasm_limits_t limits;
    uint8_t flags, page_log2;
    wasm_valtype_t value, element;
    wasm_mutability_t writable;
    struct igata_type *tag_signature;
    wasm_valtype_vec_t params, results;
    wasm_valtype_t kinds[128];
    wasm_valtype_t *refs[128];
} wasm_externtype_t;
typedef wasm_externtype_t wasm_functype_t;
typedef struct igata_host_func igata_host_func_t;
typedef struct igata_native igata_native_t;
typedef struct igata_host_info {
    uint64_t owner, key;
    wasm_externkind_t kind;
    void *data;
    void (*finalize)(void *);
    struct igata_host_info *next;
} igata_host_info_t;
typedef struct igata_instance wasm_instance_t;
typedef struct { wasm_ref_t *ref; uint64_t token; } igata_callback_entry_t;
typedef struct {
    igata_limits_t limits;
    igata_host_info_t *info;
    wasm_instance_t *instances;
    igata_callback_entry_t *callbacks;
    size_t count, capacity;
} wasm_store_t;
typedef struct igata_handle {
    wasm_store_t *store;
    wasm_instance_t *instance;
    uint64_t id;
    size_t index;
    uint64_t raw;
    wasm_valkind_t kind;
    igata_native_t *native;
} wasm_func_t;
struct igata_instance {
    wasm_store_t *store;
    wasm_instance_t *next;
    wasm_ref_t identity;
    size_t refs;
    bool linked;
    uint64_t id;
    igata_host_func_t *bindings;
    wasm_func_t **retained;
    size_t count;
};
typedef wasm_func_t wasm_foreign_t;
typedef wasm_func_t wasm_global_t;
typedef wasm_func_t wasm_table_t;
typedef wasm_func_t wasm_memory_t;
typedef wasm_func_t wasm_tag_t;
typedef wasm_func_t wasm_extern_t;
typedef struct { size_t size; wasm_extern_t **data; } wasm_extern_vec_t;
typedef char byte_t;
typedef byte_t wasm_byte_t;
typedef struct { size_t size; byte_t *data; } wasm_byte_vec_t;
typedef wasm_byte_vec_t wasm_name_t;
typedef wasm_name_t wasm_message_t;
static inline void wasm_instance_delete(wasm_instance_t *);
static inline wasm_instance_t *wasm_instance_copy(const wasm_instance_t *instance) {
    wasm_instance_t *copy = (wasm_instance_t *)instance;
    if (copy) ++copy->refs;
    return copy;
}
/* frames */
enum { IGATA_TRAP_REF = 253, IGATA_MODULE_REF = 254 };
typedef struct { wasm_ref_t identity; } wasm_module_t;
typedef struct {
    wasm_ref_t identity;
    uint32_t code;
    uint8_t owned;
    wasm_message_t text;
    uint64_t tag, owner;
    wasm_val_vec_t payload;
    wasm_frame_vec_t trace;
} wasm_trap_t;

typedef struct {
    const char *name;
    size_t len;
    const char *params;
    size_t inputs;
    const char *results;
    size_t outputs;
} igata_signature_t;
typedef struct {
    const char *module;
    size_t module_len;
    igata_signature_t signature;
    wasm_externkind_t kind;
    wasm_mutability_t writable;
    wasm_limits_t limits;
    uint8_t flags, page_log2;
} igata_import_t;
static const igata_import_t igata_imports[] = {
/* imports */
    {NULL, 0, {NULL, 0, NULL, 0, NULL, 0}, 0, 0, {0, 0}, 0, 0}
};
#define IGATA_IMPORT_COUNT (sizeof igata_imports / sizeof igata_imports[0] - 1)
static inline size_t igata_import_count(void) { return IGATA_IMPORT_COUNT; }
typedef wasm_trap_t *(*wasm_func_callback_with_env_t)(void *, const wasm_val_vec_t *, wasm_val_vec_t *);
struct igata_host_func {
    wasm_func_callback_with_env_t callback;
    void *env;
};
typedef struct {
    wasm_externkind_t kind;
    uint32_t index;
    wasm_valkind_t value;
    uint8_t writable, shared, wide, page_log2;
    uint64_t min, max;
} igata_entity_t;
static const igata_entity_t igata_entities[] = {
/* entities */
};
static const igata_signature_t igata_exports[] = {
/* signatures */
};
#define IGATA_EXPORT_COUNT (sizeof igata_exports / sizeof igata_exports[0])
typedef struct { uint32_t function, signature; } igata_ref_slot_t;
/* references */
static inline size_t igata_ref_count(void) {
    return sizeof igata_ref_slots / sizeof igata_ref_slots[0] - 1;
}
static inline const igata_signature_t *igata_function_signature(const wasm_func_t *f) {
    if (f->index < IGATA_EXPORT_COUNT) return &igata_exports[f->index];
    size_t i = f->index - IGATA_EXPORT_COUNT;
    if (i < igata_ref_count()) return &igata_ref_types[igata_ref_slots[i].signature];
    i -= igata_ref_count();
    const size_t count = sizeof igata_callbacks / sizeof igata_callbacks[0] - 1;
    return i < count ? &igata_callbacks[i] : NULL;
}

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
static inline wasm_val_t igata_ref_value(wasm_valkind_t kind, wasm_ref_t *ref) {
    wasm_val_t v; v.kind = kind; v.of.ref = ref; return v;
}
#define WASM_REF_VAL(x) igata_ref_value(WASM_EXTERNREF, (x))
#define WASM_INIT_VAL WASM_REF_VAL(NULL)
#define WASM_I32_VAL(x) igata_i32(x)
#define WASM_I64_VAL(x) igata_i64(x)
#define WASM_F32_VAL(x) igata_f32(x)
#define WASM_F64_VAL(x) igata_f64(x)

static inline void wasm_val_init_ptr(wasm_val_t *out, void *ptr) {
#if UINTPTR_MAX == UINT32_MAX
    *out = WASM_I32_VAL((int32_t)(intptr_t)ptr);
#else
    *out = WASM_I64_VAL((int64_t)(intptr_t)ptr);
#endif
}
static inline void *wasm_val_ptr(const wasm_val_t *v) {
#if UINTPTR_MAX == UINT32_MAX
    return (void *)(intptr_t)v->of.i32;
#else
    return (void *)(intptr_t)v->of.i64;
#endif
}
static inline const char *igata_error(uint32_t code) {
    static const char *const names[] = {
        "OK", "InvalidArguments", "InvalidReference", "UnknownExport",
        "Unreachable", "IntegerDivisionByZero", "IntegerOverflow",
        "MemoryOutOfBounds", "FuelExhausted", "StackOverflow",
        "ResourceLimitExceeded", "InvalidConversionToInteger", "TableOutOfBounds",
        "DeadlineExceeded", "Cancelled", "NullReference", "ArrayOutOfBounds",
        "UnalignedAtomic", "WaitOnUnsharedMemory", "IndirectCallTypeMismatch",
        "UninitializedElement", "UnknownImport", "UncaughtException",
        "InvalidException", "HostException", "Exit", "ComponentLocked",
        "UnhandledSuspension"
    };
    return code < sizeof names / sizeof names[0] ? names[code] : "GuestTrap";
}
static inline wasm_trap_t *igata_trap(uint32_t code) {
    wasm_trap_t *t = (wasm_trap_t *)malloc(sizeof *t);
    static wasm_trap_t allocation_failure = {{NULL, NULL, 0, SIZE_MAX, 0, IGATA_TRAP_REF, NULL}, 10, 0, {0, NULL}, 0, 0, {0, NULL}, {0, NULL}};
    if (!t) return &allocation_failure;
    memset(t, 0, sizeof *t);
    t->identity.index = SIZE_MAX;
    t->identity.kind = IGATA_TRAP_REF;
    t->identity.raw = igata_abi_identity().value;
    t->code = code; t->owned = 1;
    return t;
}
static inline void wasm_val_vec_delete(wasm_val_vec_t *);
static inline void wasm_trap_delete(wasm_trap_t *t) {
    if (t && t->owned) {
        wasm_frame_vec_delete(&t->trace);
        wasm_val_vec_delete(&t->payload);
        free(t->text.data);
        free(t);
    }
}
static inline wasm_frame_t *wasm_trap_origin(const wasm_trap_t *trap) {
    return trap && trap->trace.size ? wasm_frame_copy(trap->trace.data[0]) : NULL;
}
static inline void wasm_trap_trace(const wasm_trap_t *trap, wasm_frame_vec_t *out) {
    wasm_frame_vec_copy(out, &trap->trace);
}
static inline void wasm_trap_message(const wasm_trap_t *t, wasm_message_t *out) {
    const char *text = t->text.data ? t->text.data : igata_error(t->code);
    out->size = t->text.data ? t->text.size : strlen(text) + 1;
    out->data = (char *)malloc(out->size);
    if (out->data) memcpy(out->data, text, out->size);
    else out->size = 0;
}
static inline void wasm_byte_vec_delete(wasm_message_t *v) {
    free(v->data); v->data = NULL; v->size = 0;
}

typedef wasm_trap_t *(*wasm_func_callback_t)(const wasm_val_vec_t *, wasm_val_vec_t *);
struct igata_native {
    const void *store;
    uint64_t token;
    size_t refs;
    wasm_functype_t *type;
    wasm_func_callback_t plain;
    wasm_func_callback_with_env_t callback;
    void *env;
    void (*finalize)(void *);
};
static inline bool wasm_instance_same(const wasm_instance_t *a, const wasm_instance_t *b) { return a == b; }
static inline wasm_instance_t *igata_retain_guest(wasm_store_t *store, uint64_t id) {
    if (!store || !id) return NULL;
    for (wasm_instance_t *vm = store->instances; vm; vm = vm->next)
        if (vm->id == id) return wasm_instance_copy(vm);
    return NULL;
}
static inline wasm_trap_t *wasm_trap_copy(const wasm_trap_t *);
static inline void wasm_module_delete(wasm_module_t *);
static inline wasm_module_t *wasm_module_copy(const wasm_module_t *);
static inline void wasm_extern_delete(wasm_extern_t *e) {
    if (e && e->kind == IGATA_TRAP_REF) { wasm_trap_delete((wasm_trap_t *)e); return; }
    if (e && e->kind == IGATA_MODULE_REF) { wasm_module_delete((wasm_module_t *)e); return; }
    if (e && e->native && --e->native->refs == 0) {
        if (e->native->finalize) e->native->finalize(e->native->env);
        if (e->native->type->kind == WASM_EXTERN_GLOBAL) (void)igata_abi_global(e->raw, 3, 0, 0);
        if (e->native->type->kind == WASM_EXTERN_MEMORY) (void)igata_abi_memory_control(e->raw, 2, 0);
        if (e->native->type->kind == WASM_EXTERN_TABLE) (void)igata_abi_table(e->raw, 0, 0, 0, 0);
        free(e->native->type->tag_signature);
        free(e->native->type);
        free(e->native);
    }
    if (e && e->instance) wasm_instance_delete(e->instance);
    free(e);
}

static inline igata_limits_t igata_limits_default(void) { return igata_abi_defaults(); }
static inline wasm_extern_t *wasm_extern_copy(const wasm_extern_t *e) {
    if (!e) return NULL;
    if (e->kind == IGATA_TRAP_REF) return (wasm_ref_t *)wasm_trap_copy((const wasm_trap_t *)e);
    if (e->kind == IGATA_MODULE_REF) return (wasm_ref_t *)wasm_module_copy((const wasm_module_t *)e);
    wasm_extern_t *out = (wasm_extern_t *)malloc(sizeof *out);
    if (out) {
        *out = *e;
        if (out->native) ++out->native->refs;
        if (out->instance) wasm_instance_copy(out->instance);
    }
    return out;
}
/* Store-local opaque tokens occupy a disjoint range from guest aggregates,
 * i31s, continuations, function IDs and internal string handles. */
#define IGATA_FOREIGN_TOKEN UINT64_C(0x3000000000000000)
static inline bool igata_is_foreign(const wasm_ref_t *r) {
    return r && r->kind == WASM_EXTERNREF && r->index == SIZE_MAX && (r->raw >> 60) == 3;
}
static inline const wasm_func_t *igata_bound_function(const wasm_instance_t *vm, uint64_t index) {
    if (!vm || index >= vm->count) return NULL;
    for (size_t i = 0; i < vm->count; ++i) {
        if (igata_imports[i].kind == WASM_EXTERN_FUNC && index-- == 0) return vm->retained[i];
    }
    return NULL;
}
/* callbacks */
static inline wasm_ref_t *igata_reference(wasm_store_t *store, uint64_t id, wasm_valkind_t kind, uint64_t raw) {
    if (raw == UINT64_MAX) return NULL;
    if ((kind == WASM_FUNCREF && raw >> 59 == 7) || (kind == WASM_EXTERNREF && raw >> 58 == 13))
        return wasm_extern_copy(igata_callback_at(store, raw));
    wasm_ref_t *r = (wasm_ref_t *)malloc(sizeof *r);
    if (!r) return NULL;
    r->store = store; r->native = NULL; r->id = id; r->raw = raw; r->kind = kind;
    r->index = SIZE_MAX;
    if (igata_is_foreign(r)) r->id = 0;
    r->instance = igata_retain_guest(store, r->id);
    if (r->kind == WASM_FUNCREF) {
        const wasm_func_t *bound = igata_bound_function(r->instance, raw);
        if (bound) {
            wasm_ref_t *result = wasm_extern_copy(bound);
            wasm_extern_delete(r);
            return result;
        }
        size_t lo = 0, hi = igata_ref_count();
        while (lo < hi) {
            size_t mid = lo + (hi - lo) / 2;
            if (igata_ref_slots[mid].function < raw) lo = mid + 1;
            else hi = mid;
        }
        if (lo < igata_ref_count() && igata_ref_slots[lo].function == raw) {
            r->index = IGATA_EXPORT_COUNT + lo;
            return r;
        }
        for (size_t slot = 0; slot < IGATA_EXPORT_COUNT; ++slot) {
            if (igata_entities[slot].kind == WASM_EXTERN_FUNC && igata_entities[slot].index == r->raw) {
                r->index = slot;
                return r;
            }
        }
        igata_status_t type = igata_abi_dynamic_type(id, raw);
        if (!type.error) r->index = (size_t)type.value;
    }
    return r;
}
static inline bool igata_ref_valid(wasm_store_t *store, uint64_t id, wasm_valkind_t kind, const wasm_ref_t *r) {
    if (!r) return true;
    if (igata_is_foreign(r)) return store && r->store == store && kind == WASM_EXTERNREF;
    if (r->native || r->id != id || r->kind != kind) return false;
    return r->index == SIZE_MAX || kind == WASM_FUNCREF;
}
static inline bool igata_raw_ref(wasm_store_t *store, uint64_t id, wasm_valkind_t kind,
        const wasm_ref_t *r, uint64_t *out) {
    if (kind == WASM_EXTERNREF && r && r->kind == WASM_EXTERNREF &&
            r->instance && r->index == SIZE_MAX && r->id != id && id)
        return igata_register_callback(store, r, out);
    if (kind == WASM_FUNCREF && r && r->kind == WASM_FUNCREF && store && id && r->id != id) {
        wasm_instance_t *vm = store->instances;
        while (vm && vm->id != id) vm = vm->next;
        if (vm) {
            size_t index = 0;
            for (size_t i = 0; i < vm->count; ++i) {
                if (igata_imports[i].kind != WASM_EXTERN_FUNC) continue;
                const wasm_func_t *bound = vm->retained[i];
                if (bound->native == r->native && bound->id == r->id && bound->raw == r->raw) {
                    *out = index;
                    return true;
                }
                ++index;
            }
        }
        if (r->instance) return igata_register_callback(store, r, out);
    }
    if (kind == WASM_FUNCREF && r && r->native && r->kind == WASM_FUNCREF)
        return igata_register_callback(store, r, out);
    if (!igata_ref_valid(store, id, kind, r)) return false;
    *out = r ? r->raw : UINT64_MAX;
    return true;
}
static inline bool igata_store_ref(wasm_store_t *store, wasm_valkind_t kind,
        const wasm_ref_t *ref, uint64_t *raw) {
    if (!ref) { *raw = UINT64_MAX; return true; }
    if (!store || ref->store != store || ref->kind != kind) return false;
    if (igata_is_foreign(ref)) { *raw = ref->raw; return true; }
    if (kind == WASM_EXTERNREF && (!ref->instance || ref->index != SIZE_MAX)) return false;
    if (!ref->native && !ref->instance) return false;
    return igata_register_callback(store, ref, raw);
}
static inline bool igata_ref_kind(wasm_valkind_t k) { return k == WASM_FUNCREF || k == WASM_EXTERNREF; }
static inline void wasm_val_delete(wasm_val_t *v) {
    if (igata_ref_kind(v->kind)) { wasm_extern_delete(v->of.ref); v->of.ref = NULL; }
}
static inline void wasm_val_copy(wasm_val_t *out, const wasm_val_t *v) {
    *out = *v;
    if (igata_ref_kind(v->kind)) out->of.ref = wasm_extern_copy(v->of.ref);
}
static inline void wasm_val_vec_new_empty(wasm_val_vec_t *v) { v->size = 0; v->data = NULL; }
static inline void wasm_val_vec_new_uninitialized(wasm_val_vec_t *v, size_t n) {
    v->data = n ? (wasm_val_t *)calloc(n, sizeof *v->data) : NULL;
    v->size = v->data ? n : 0;
}
static inline void wasm_val_vec_new(wasm_val_vec_t *v, size_t n, const wasm_val_t data[]) {
    wasm_val_vec_new_uninitialized(v, n);
    if (v->size) memcpy(v->data, data, n * sizeof *data);
}
static inline void igata_delete_values(wasm_val_t *data, size_t n) {
    for (size_t i = 0; i < n; ++i) wasm_val_delete(&data[i]);
}
static inline void wasm_val_vec_delete(wasm_val_vec_t *v) {
    igata_delete_values(v->data, v->size);
    free(v->data); wasm_val_vec_new_empty(v);
}
static inline void wasm_val_vec_copy(wasm_val_vec_t *v, const wasm_val_vec_t *src) {
    wasm_val_vec_new_uninitialized(v, src->size);
    for (size_t i = 0; i < v->size; ++i) {
        const wasm_val_t *item = &src->data[i];
        wasm_val_copy(&v->data[i], item);
        if (igata_ref_kind(item->kind) && item->of.ref && !v->data[i].of.ref) {
            wasm_val_vec_delete(v);
            return;
        }
    }
}
static inline bool igata_pack(wasm_store_t *store, uint64_t id, igata_packet_t *packet, size_t i, const wasm_val_t *v) {
    switch (v->kind) {
        case WASM_I32: packet->words[i] = (uint32_t)v->of.i32; break;
        case WASM_I64: packet->words[i] = (uint64_t)v->of.i64; break;
        case WASM_F32: { uint32_t bits; memcpy(&bits, &v->of.f32, 4); packet->words[i] = bits; break; }
        case WASM_F64: memcpy(&packet->words[i], &v->of.f64, 8); break;
        case IGATA_V128: packet->words[i] = v->of.v128.lo; packet->high[i] = v->of.v128.hi; break;
        case WASM_FUNCREF:
        case WASM_EXTERNREF:
            if (!igata_raw_ref(store, id, v->kind, v->of.ref, &packet->words[i])) return false;
            break;
    }
    return true;
}
static inline bool igata_unpack(wasm_store_t *store, uint64_t id, const igata_packet_t *packet, size_t i, wasm_val_t *v) {
    uint32_t low = (uint32_t)packet->words[i];
    switch (v->kind) {
        case WASM_I32: memcpy(&v->of.i32, &low, 4); break;
        case WASM_I64: memcpy(&v->of.i64, &packet->words[i], 8); break;
        case WASM_F32: memcpy(&v->of.f32, &low, 4); break;
        case WASM_F64: memcpy(&v->of.f64, &packet->words[i], 8); break;
        case IGATA_V128: v->of.v128.lo = packet->words[i]; v->of.v128.hi = packet->high[i]; break;
        case WASM_FUNCREF:
        case WASM_EXTERNREF:
            v->of.ref = igata_reference(store, id, v->kind, packet->words[i]);
            return v->of.ref || packet->words[i] == UINT64_MAX;
    }
    return true;
}

/* A catch can consume a provider exception, then raise a different one.
 * Keep the original traps by invocation-local ordinal until Rust tells
 * us which exception actually escaped the outermost call. */
typedef struct {
    wasm_trap_t *host;
    wasm_trap_t **linked;
    size_t size, capacity;
} igata_pending_t;
static inline uint32_t igata_forward(igata_pending_t *p, wasm_trap_t *trap) {
    if (p->size == UINT32_MAX) return 0;
    if (p->size == p->capacity) {
        if (p->capacity > SIZE_MAX / (2 * sizeof *p->linked)) return 0;
        size_t n = p->capacity ? p->capacity * 2 : 4;
        void *data = realloc(p->linked, n * sizeof *p->linked);
        if (!data) return 0;
        p->linked = (wasm_trap_t **)data;
        p->capacity = n;
    }
    p->linked[p->size++] = trap;
    return (uint32_t)p->size;
}
static inline wasm_trap_t *igata_pending_take(igata_pending_t *p, uint64_t selected) {
    wasm_trap_t *out = p->host;
    for (size_t i = 0; i < p->size; ++i) {
        if (i + 1 == selected) { wasm_trap_delete(out); out = p->linked[i]; }
        else wasm_trap_delete(p->linked[i]);
    }
    free(p->linked);
    return out;
}

/* Each instance reserves one identity after its own for every tag. */
static inline uint64_t igata_tag_key(const wasm_tag_t *tag) {
    return tag->native ? tag->raw : tag->id + 1 + tag->raw;
}
static inline igata_packet_t igata_dispatch(uintptr_t context, uintptr_t slot, uint64_t id, size_t index, igata_packet_t p) {
    p.error = 1;
    if (!context) return p;
    wasm_instance_t *vm = (wasm_instance_t *)context;
    if (index == SIZE_MAX - 1) {
        const wasm_ref_t *ref = igata_callback_at(vm->store, p.words[0]);
        if (ref && !ref->native && ref->id == id) {
            p.words[0] = ref->raw;
            p.error = 0;
        }
        return p;
    }
    if (index == SIZE_MAX) {
        /* Canonicalize a reference stored into a cross-instance table.
         * The provider owns its execution lock, so dynamic signatures
         * arrive with the request instead of requiring a nested call. */
        wasm_func_t *ref;
        if (p.tag_index == WASM_EXTERNREF) {
            ref = igata_reference(vm->store, id, WASM_EXTERNREF, p.words[0]);
        } else if (p.high[0]) {
            ref = (wasm_func_t *)calloc(1, sizeof *ref);
            if (!ref) return p;
            ref->store = vm->store;
            ref->instance = igata_retain_guest(vm->store, id);
            ref->id = id;
            ref->kind = WASM_FUNCREF;
            ref->index = (size_t)p.high[0];
            ref->raw = p.words[0];
        } else {
            const wasm_func_t *bound = igata_bound_function(vm, p.words[0]);
            ref = bound ? wasm_extern_copy(bound) : igata_reference(vm->store, id, WASM_FUNCREF, p.words[0]);
        }
        if (ref && igata_register_callback(vm->store, ref, &p.words[0])) p.error = 0;
        wasm_extern_delete(ref);
        return p;
    }
    igata_host_func_t dynamic;
    igata_host_func_t *f;
    const igata_signature_t *sig;
    if ((uint64_t)index >> 59 == 7) {
        wasm_func_t *cb = igata_callback_at(vm->store, index);
        if (!cb) { p.error = 2; return p; }
        size_t ordinal = (size_t)(((uint64_t)index >> 32) & 0x7ffffff);
        const size_t count = sizeof igata_callbacks / sizeof igata_callbacks[0] - 1;
        if (ordinal >= count) { p.error = 19; return p; }
        sig = &igata_callbacks[ordinal];
        dynamic.callback = cb->native ? igata_native_dispatch : igata_guest_dispatch;
        dynamic.env = cb->native ? (void *)cb->native : (void *)cb;
        f = &dynamic;
    } else {
        if (index >= igata_import_count()) return p;
        sig = &igata_imports[index].signature;
        f = &vm->bindings[index];
        if (igata_imports[index].kind != WASM_EXTERN_FUNC) {
            const wasm_extern_t *g = (const wasm_extern_t *)f->env;
            p.error = 0;
            p.count = 1;
            p.words[0] = igata_imports[index].kind == WASM_EXTERN_TAG ? igata_tag_key(g) : g->raw;
            p.high[0] = g->native ? 0 : g->id;
            return p;
        }
    }
    if (p.count != sig->inputs) return p;
    wasm_val_t in[IGATA_PACKET_SLOTS], out[IGATA_PACKET_SLOTS];
    for (size_t i = 0; i < sig->inputs; ++i) {
        in[i].kind = (wasm_valkind_t)sig->params[i];
        if (!igata_unpack(vm->store, id, &p, i, &in[i])) {
            igata_delete_values(in, i);
            p.error = 10;
            return p;
        }
    }
    for (size_t i = 0; i < sig->outputs; ++i) out[i].kind = UINT8_MAX;
    wasm_val_vec_t args = {sig->inputs, in}, results = {sig->outputs, out};
    wasm_trap_t *trap = f->callback(f->env, &args, &results);
    memset(p.high, 0, sizeof p.high);
    if (trap) {
        p.error = trap->code ? trap->code : 1;
        bool linked = p.error == 22 && slot;
        p.tag_index = 0;
        if (linked) {
            p.tag_index = igata_forward((igata_pending_t *)slot, trap);
            if (!p.tag_index) { linked = false; p.error = 10; }
            else p.error = 24;
        }
        if (p.error == 24) {
            p.tag = trap->owner ? trap->owner + 1 + trap->tag : trap->tag;
            p.count = (uint32_t)trap->payload.size;
            if (trap->payload.size > IGATA_PACKET_SLOTS) p.error = 23;
            else for (size_t i = 0; i < trap->payload.size; ++i) {
                if (!igata_pack(vm->store, id, &p, i, &trap->payload.data[i])) { p.error = 2; break; }
            }
        }
        if (!linked) {
            if (slot && (trap->text.data || trap->trace.size)) {
                igata_pending_t *target = (igata_pending_t *)slot;
                wasm_trap_delete(target->host);
                target->host = trap;
            } else wasm_trap_delete(trap);
        }
    } else if (results.size == sig->outputs && results.data == out) {
        p.count = (uint32_t)sig->outputs;
        p.error = 0;
        for (size_t i = 0; i < results.size; ++i) {
            if (out[i].kind != (wasm_valkind_t)sig->results[i]) { p.error = 1; break; }
            if (!igata_pack(vm->store, id, &p, i, &out[i])) { p.error = 2; break; }
        }
    }
    igata_delete_values(in, sig->inputs);
    igata_delete_values(out, sig->outputs);
    return p;
}

static inline bool igata_tag_matches(const igata_import_t *decl, const wasm_tag_t *t) {
    if (!t) return false;
    if (t->native) return t->native->type->kind == WASM_EXTERN_TAG &&
        igata_signature_matches(&decl->signature, t->native->type->tag_signature);
    if (!t->instance || t->index >= IGATA_EXPORT_COUNT || igata_entities[t->index].kind != WASM_EXTERN_TAG ||
        igata_entities[t->index].index != t->raw) return false;
    return igata_signatures_equal(&igata_exports[t->index], &decl->signature);
}

static inline bool igata_global_matches(const igata_import_t *decl, const wasm_global_t *g) {
    if (!g) return false;
    wasm_valkind_t kind = (wasm_valkind_t)decl->signature.results[0];
    if (g->native) {
        const wasm_externtype_t *type = g->native->type;
        return type->kind == WASM_EXTERN_GLOBAL && type->flags == decl->flags &&
            type->writable == decl->writable && type->value.kind == kind;
    }
    if (!g->instance || g->index >= IGATA_EXPORT_COUNT) return false;
    const igata_entity_t *info = &igata_entities[g->index];
    return info->kind == WASM_EXTERN_GLOBAL && info->index == g->raw &&
        info->shared == decl->flags && info->writable == decl->writable && info->value == kind;
}

static inline bool igata_table_matches(const igata_import_t *decl, const wasm_table_t *t) {
    if (!t) return false;
    wasm_valkind_t kind = (wasm_valkind_t)decl->signature.results[0];
    if (t->native) {
        const wasm_externtype_t *type = t->native->type;
        if (type->kind != WASM_EXTERN_TABLE || type->flags != decl->flags ||
            type->element.kind != kind || type->limits.max > decl->limits.max) return false;
        igata_words_t size = igata_abi_table(t->raw, 2, 0, 0, 0);
        return !size.error && size.lo >= decl->limits.min;
    }
    if (!t->instance || t->index >= IGATA_EXPORT_COUNT) return false;
    const igata_entity_t *info = &igata_entities[t->index];
    if (info->kind != WASM_EXTERN_TABLE || info->index != t->raw || info->value != kind ||
        (info->shared | (info->wide << 1)) != decl->flags ||
        (decl->limits.max != UINT32_MAX && info->max > decl->limits.max)) return false;
    igata_words_t size = igata_abi_resource(t->id, t->index, 0, 0, 0);
    return !size.error && size.lo >= decl->limits.min;
}

static inline bool igata_memory_matches(const igata_import_t *decl, const wasm_memory_t *m) {
    if (!m) return false;
    if (m->native) {
        const wasm_externtype_t *type = m->native->type;
        if (type->kind != WASM_EXTERN_MEMORY || type->flags != decl->flags ||
            type->page_log2 != decl->page_log2 || type->limits.max > decl->limits.max) return false;
        igata_status_t size = igata_abi_memory_control(m->raw, 0, 0);
        return !size.error && size.value >= decl->limits.min;
    }
    if (!m->instance || m->index >= IGATA_EXPORT_COUNT) return false;
    const igata_entity_t *info = &igata_entities[m->index];
    if (info->kind != WASM_EXTERN_MEMORY || info->index != m->raw ||
        (info->shared | (info->wide << 1)) != decl->flags || info->page_log2 != decl->page_log2 ||
        (decl->limits.max != UINT32_MAX && info->max > decl->limits.max)) return false;
    igata_words_t size = igata_abi_resource(m->id, m->index, 0, 0, 0);
    return !size.error && size.lo >= decl->limits.min;
}

static inline wasm_instance_t *igata_bind(wasm_store_t *store,
        igata_limits_t limits, const igata_host_func_t *bindings, size_t count,
        wasm_extern_t **retained, wasm_trap_t **trap) {
    if (trap) *trap = NULL;
    bool standard = store != NULL;
    if (count != igata_import_count() || (count && !bindings)) {
        if (trap) *trap = igata_trap(21);
        return NULL;
    }
    for (size_t i = 0; i < count; ++i) {
        if (igata_imports[i].kind == WASM_EXTERN_GLOBAL) {
            const wasm_global_t *g = (const wasm_global_t *)bindings[i].env;
            if (bindings[i].callback || !igata_global_matches(&igata_imports[i], g)) {
                if (trap) *trap = igata_trap(21);
                return NULL;
            }
        } else if (igata_imports[i].kind == WASM_EXTERN_TAG) {
            const wasm_tag_t *t = (const wasm_tag_t *)bindings[i].env;
            if (bindings[i].callback || !igata_tag_matches(&igata_imports[i], t)) {
                if (trap) *trap = igata_trap(21);
                return NULL;
            }
        } else if (igata_imports[i].kind == WASM_EXTERN_TABLE) {
            const wasm_table_t *t = (const wasm_table_t *)bindings[i].env;
            const igata_import_t *decl = &igata_imports[i];
            if (bindings[i].callback || !igata_table_matches(decl, t)) {
                if (trap) *trap = igata_trap(21);
                return NULL;
            }
        } else if (igata_imports[i].kind == WASM_EXTERN_MEMORY) {
            const wasm_memory_t *m = (const wasm_memory_t *)bindings[i].env;
            const igata_import_t *decl = &igata_imports[i];
            if (bindings[i].callback || !igata_memory_matches(decl, m)) {
                if (trap) *trap = igata_trap(21);
                return NULL;
            }
        } else if (!bindings[i].callback) {
            if (trap) *trap = igata_trap(21);
            return NULL;
        }
    }
    for (size_t i = 0; i < count; ++i) {
        if (igata_imports[i].kind == WASM_EXTERN_FUNC) continue;
        const wasm_extern_t *e = (const wasm_extern_t *)bindings[i].env;
        if (!store) store = e->store;
        if (store != e->store) {
            if (trap) *trap = igata_trap(21);
            return NULL;
        }
    }
    wasm_instance_t *vm = (wasm_instance_t *)calloc(1, sizeof *vm);
    if (!vm) { if (trap) *trap = igata_trap(10); return NULL; }
    vm->store = store;
    vm->refs = 1;
    vm->bindings = NULL;
    vm->retained = retained;
    vm->count = retained ? count : 0;
    if (count) {
        vm->bindings = (igata_host_func_t *)calloc(count, sizeof *bindings);
        if (!vm->bindings) { free(vm); if (trap) *trap = igata_trap(10); return NULL; }
        memcpy(vm->bindings, bindings, count * sizeof *bindings);
    }
    igata_pending_t pending = {NULL, NULL, 0, 0};
    igata_status_t s = igata_abi_new(limits, (uintptr_t)vm, igata_dispatch, (uintptr_t)&pending);
    wasm_trap_t *host = igata_pending_take(&pending, 0);
    if (s.error) {
        free(vm->bindings);
        free(vm);
        if (trap) *trap = host ? host : igata_trap(s.error);
        else wasm_trap_delete(host);
        return NULL;
    }
    wasm_trap_delete(host);
    vm->id = s.value;
    vm->identity.store = store;
    vm->identity.instance = vm;
    vm->identity.id = vm->id;
    vm->identity.index = SIZE_MAX;
    vm->identity.kind = UINT8_MAX;
    if (standard) {
        vm->linked = true;
        vm->next = store->instances;
        store->instances = vm;
        /* An active element or start function may have published a
         * function before the instance became callable. */
        for (size_t i = 0; i < store->count; ++i) {
            wasm_func_t *entry = store->callbacks[i].ref;
            if (!entry->native && !entry->instance && entry->id == vm->id)
                entry->instance = wasm_instance_copy(vm);
        }
    }
    return vm;
}
static inline wasm_instance_t *igata_instance_with_imports(
        igata_limits_t limits, const igata_host_func_t *bindings, size_t count, wasm_trap_t **trap) {
    return igata_bind(NULL, limits, bindings, count, NULL, trap);
}
static inline wasm_instance_t *igata_instance_with_limits(igata_limits_t limits, wasm_trap_t **trap) {
    return igata_instance_with_imports(limits, NULL, 0, trap);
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
    if (vm && --vm->refs == 0) {
        if (vm->linked) {
            wasm_instance_t **slot = &vm->store->instances;
            while (*slot && *slot != vm) slot = &(*slot)->next;
            if (*slot) *slot = vm->next;
        }
        igata_abi_drop(vm->id);
        for (size_t i = 0; i < vm->count; ++i) wasm_extern_delete(vm->retained[i]);
        free(vm->retained);
        free(vm->bindings);
        free(vm);
    }
}
static inline igata_status_t igata_memory_size(const wasm_instance_t *vm) {
    return igata_abi_memory(vm->id, SIZE_MAX, 0, 0, 2, 0);
}
static inline igata_status_t igata_memory_read(const wasm_instance_t *vm, uint64_t offset, uint32_t n) {
    return igata_abi_memory(vm->id, SIZE_MAX, offset, n, 0, 0);
}
static inline igata_status_t igata_memory_write(const wasm_instance_t *vm, uint64_t offset, uint32_t n, uint64_t bits) {
    return igata_abi_memory(vm->id, SIZE_MAX, offset, n, 1, bits);
}
static inline void igata_init_handle(wasm_extern_t *f, uint64_t id, size_t slot) {
    f->instance = NULL; f->store = NULL; f->native = NULL; f->id = id; f->index = slot; f->raw = igata_entities[slot].index;
    f->kind = igata_entities[slot].kind == WASM_EXTERN_FUNC ? WASM_FUNCREF : WASM_EXTERNREF;
}
static inline wasm_externkind_t wasm_extern_kind(const wasm_extern_t *e) {
    if (e && e->native) return e->native->type->kind;
    if (e && e->kind == WASM_FUNCREF && e->index >= IGATA_EXPORT_COUNT &&
            igata_function_signature(e)) return WASM_EXTERN_FUNC;
    return e && e->index < IGATA_EXPORT_COUNT ? igata_entities[e->index].kind : (wasm_externkind_t)UINT8_MAX;
}
static inline void wasm_extern_vec_delete(wasm_extern_vec_t *v) {
    for (size_t i = 0; i < v->size; ++i) wasm_extern_delete(v->data[i]);
    free(v->data); v->size = 0; v->data = NULL;
}
static inline void wasm_instance_exports(const wasm_instance_t *vm, wasm_extern_vec_t *out) {
    out->size = 0;
    out->data = (wasm_extern_t **)calloc(IGATA_EXPORT_COUNT, sizeof *out->data);
    if (!out->data) return;
    for (size_t i = 0; i < IGATA_EXPORT_COUNT; ++i) {
        wasm_externkind_t kind = igata_entities[i].kind;
        if (kind == WASM_EXTERN_FUNC) {
            const wasm_func_t *bound = igata_bound_function(vm, igata_entities[i].index);
            if (bound) {
                wasm_func_t *copy = wasm_extern_copy(bound);
                if (!copy) { wasm_extern_vec_delete(out); return; }
                out->data[out->size++] = copy;
                continue;
            }
        }
        if (kind == WASM_EXTERN_GLOBAL || kind == WASM_EXTERN_MEMORY || kind == WASM_EXTERN_TABLE || kind == WASM_EXTERN_TAG) {
            size_t index = 0;
            const wasm_extern_t *bound = NULL;
            for (size_t j = 0; j < igata_import_count(); ++j) {
                if (igata_imports[j].kind == kind && index++ == igata_entities[i].index) {
                    bound = (const wasm_extern_t *)vm->bindings[j].env;
                    break;
                }
            }
            if (bound) {
                wasm_extern_t *copy = wasm_extern_copy(bound);
                if (!copy) { wasm_extern_vec_delete(out); return; }
                out->data[out->size++] = copy;
                continue;
            }
        }
        wasm_extern_t *f = (wasm_extern_t *)malloc(sizeof *f);
        if (!f) { wasm_extern_vec_delete(out); return; }
        igata_init_handle(f, vm->id, i);
        f->store = vm->store;
        if (vm->linked) f->instance = wasm_instance_copy(vm);
        out->data[out->size++] = f;
    }
}

static inline wasm_func_t *igata_find(const wasm_instance_t *vm, const char *name, size_t len) {
    if (!vm || !name) return NULL;
    for (size_t i = 0; i < IGATA_EXPORT_COUNT; ++i) {
        if (igata_entities[i].kind == WASM_EXTERN_FUNC && igata_exports[i].len == len && !memcmp(igata_exports[i].name, name, len)) {
            const wasm_func_t *bound = igata_bound_function(vm, igata_entities[i].index);
            if (bound) return wasm_extern_copy(bound);
            wasm_func_t *f = (wasm_func_t *)malloc(sizeof *f);
            if (f) {
                igata_init_handle(f, vm->id, i);
                f->store = vm->store;
                if (vm->linked) f->instance = wasm_instance_copy(vm);
            }
            return f;
        }
    }
    return NULL;
}

static inline size_t wasm_func_param_arity(const wasm_func_t *f) { return f->native ? f->native->type->params.size : igata_function_signature(f)->inputs; }
static inline size_t wasm_func_result_arity(const wasm_func_t *f) { return f->native ? f->native->type->results.size : igata_function_signature(f)->outputs; }
static inline wasm_valkind_t wasm_valtype_kind(const wasm_valtype_t *v) { return v->kind; }
static inline wasm_functype_t *igata_signature_type(const igata_signature_t *s) {
    wasm_functype_t *t = (wasm_functype_t *)calloc(1, sizeof *t);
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

/* resources */

/* module */

/* types */

/* foreign */

/* exceptions */

static inline wasm_trap_t *wasm_func_call(const wasm_func_t *f, const wasm_val_vec_t *args, wasm_val_vec_t *results) {
    if (wasm_extern_kind(f) != WASM_EXTERN_FUNC || !args || !results ||
        (args->size && !args->data) || (results->size && !results->data)) return igata_trap(1);
    if (f->native) return igata_native_dispatch(f->native, args, results);
    const igata_signature_t *s = igata_function_signature(f);
    if (args->size != s->inputs || results->size != s->outputs) return igata_trap(1);
    igata_packet_t p;
    memset(&p, 0, sizeof p);
    p.count = (uint32_t)args->size;
    if (f->index >= IGATA_EXPORT_COUNT + igata_ref_count()) p.tag = f->raw;
    for (size_t i = 0; i < args->size; ++i) {
        const wasm_val_t *v = &args->data[i];
        if (v->kind != (wasm_valkind_t)s->params[i]) return igata_trap(1);
        if (!igata_pack(f->store, f->id, &p, i, v)) return igata_trap(2);
    }
    igata_pending_t pending = {NULL, NULL, 0, 0};
    igata_trace_t trace = {{0, NULL}, 0};
    p = igata_abi_call(f->id, f->index, p, (uintptr_t)&pending, (uintptr_t)&trace, igata_record_frame);
    uint64_t selected = p.error == 22 && p.tag_index == UINT32_MAX ? p.tag : 0;
    wasm_trap_t *host = igata_pending_take(&pending, selected);
    if (p.error) {
        wasm_trap_t *trap = host ? host : p.error == 22 ? igata_escaped(f, &p) : igata_trap(p.error);
        if (trap->owned && !trap->identity.store) trap->identity.store = f->store;
        if (trap->owned && !trap->trace.size) {
            wasm_frame_vec_delete(&trap->trace);
            trap->trace = trace.frames;
        } else {
            if (trap->owned) {
                igata_trace_t merged = {trap->trace, trap->trace.size};
                for (size_t i = 0; i < trace.frames.size; ++i) {
                    wasm_frame_t *frame = trace.frames.data[i];
                    igata_record_frame((uintptr_t)&merged, (uintptr_t)frame->instance, frame->index,
                        frame->offset, frame->module_offset);
                }
                trap->trace = merged.frames;
            }
            wasm_frame_vec_delete(&trace.frames);
        }
        return trap;
    }
    wasm_trap_delete(host);
    if (p.count != results->size) return igata_trap(1);
    for (size_t i = 0; i < results->size; ++i) {
        wasm_val_t *v = &results->data[i];
        v->kind = (wasm_valkind_t)s->results[i];
        if (!igata_unpack(f->store, f->id, &p, i, v)) {
            igata_delete_values(results->data, i);
            return igata_trap(10);
        }
    }
    return NULL;
}
#ifdef __cplusplus
}
#endif
#endif
