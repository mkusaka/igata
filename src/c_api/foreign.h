/* Metadata belongs to the store. Guest code sees only the opaque integer
 * token, so dropping the last native handle cannot invalidate a guest root. */
static inline wasm_foreign_t *wasm_foreign_new(wasm_store_t *store) {
    if (!store) return NULL;
    igata_status_t key = igata_abi_identity();
    if (key.error || key.value >> 60) return NULL;
    return igata_reference(store, 0, WASM_EXTERNREF, IGATA_FOREIGN_TOKEN | key.value);
}
static inline wasm_foreign_t *wasm_foreign_copy(const wasm_foreign_t *f) { return wasm_ref_copy(f); }
static inline void wasm_foreign_delete(wasm_foreign_t *f) { wasm_ref_delete(f); }
static inline bool wasm_foreign_same(const wasm_foreign_t *a, const wasm_foreign_t *b) { return wasm_ref_same(a, b); }
static inline wasm_foreign_t *wasm_ref_as_foreign(wasm_ref_t *r) { return igata_is_foreign(r) ? r : NULL; }
static inline const wasm_foreign_t *wasm_ref_as_foreign_const(const wasm_ref_t *r) {
    return igata_is_foreign(r) ? r : NULL;
}
static inline wasm_ref_t *wasm_foreign_as_ref(wasm_foreign_t *f) { return f; }
static inline const wasm_ref_t *wasm_foreign_as_ref_const(const wasm_foreign_t *f) { return f; }

#define IGATA_REF_CAST(name) \
static inline wasm_ref_t *wasm_##name##_as_ref(wasm_##name##_t *h) { return h; } \
static inline const wasm_ref_t *wasm_##name##_as_ref_const(const wasm_##name##_t *h) { return h; } \
static inline wasm_##name##_t *wasm_ref_as_##name(wasm_ref_t *r) { return wasm_extern_as_##name(r); } \
static inline const wasm_##name##_t *wasm_ref_as_##name##_const(const wasm_ref_t *r) { return wasm_extern_as_##name##_const(r); }
IGATA_REF_CAST(memory)
IGATA_REF_CAST(table)
IGATA_REF_CAST(global)
IGATA_REF_CAST(tag)
#undef IGATA_REF_CAST
static inline wasm_ref_t *wasm_extern_as_ref(wasm_extern_t *e) { return e; }
static inline const wasm_ref_t *wasm_extern_as_ref_const(const wasm_extern_t *e) { return e; }
static inline wasm_extern_t *wasm_ref_as_extern(wasm_ref_t *r) { return wasm_extern_kind(r) == UINT8_MAX ? NULL : r; }
static inline const wasm_extern_t *wasm_ref_as_extern_const(const wasm_ref_t *r) {
    return wasm_extern_kind(r) == UINT8_MAX ? NULL : r;
}
static inline wasm_ref_t *wasm_instance_as_ref(wasm_instance_t *vm) { return vm ? &vm->identity : NULL; }
static inline const wasm_ref_t *wasm_instance_as_ref_const(const wasm_instance_t *vm) { return vm ? &vm->identity : NULL; }
static inline wasm_instance_t *wasm_ref_as_instance(wasm_ref_t *r) {
    return r && r->kind == UINT8_MAX ? r->instance : NULL;
}
static inline const wasm_instance_t *wasm_ref_as_instance_const(const wasm_ref_t *r) {
    return r && r->kind == UINT8_MAX ? r->instance : NULL;
}
static inline igata_host_info_t *igata_info(const wasm_ref_t *r, bool create) {
    if (!r || !r->store) return NULL;
    wasm_externkind_t kind = r->kind == UINT8_MAX ? (wasm_externkind_t)254 : wasm_extern_kind(r);
    for (igata_host_info_t *p = r->store->info; p; p = p->next) {
        if (p->owner == r->id && p->key == r->raw && p->kind == kind) return p;
    }
    if (!create) return NULL;
    igata_host_info_t *p = (igata_host_info_t *)calloc(1, sizeof *p);
    if (p) {
        p->kind = kind;
        p->owner = r->id;
        p->key = r->raw;
        p->next = r->store->info;
        r->store->info = p;
    }
    return p;
}
static inline void *wasm_ref_get_host_info(const wasm_ref_t *r) {
    igata_host_info_t *p = igata_info(r, false);
    return p ? p->data : NULL;
}
static inline void wasm_ref_set_host_info_with_finalizer(wasm_ref_t *r, void *data, void (*finalize)(void *)) {
    igata_host_info_t *p = igata_info(r, true);
    if (!p) { if (finalize) finalize(data); return; }
    void *old = p->data;
    void (*drop)(void *) = p->finalize;
    p->data = data;
    p->finalize = finalize;
    if (drop) drop(old);
}
static inline void wasm_ref_set_host_info(wasm_ref_t *r, void *data) {
    wasm_ref_set_host_info_with_finalizer(r, data, NULL);
}
static inline void *wasm_instance_get_host_info(const wasm_instance_t *vm) {
    return wasm_ref_get_host_info(wasm_instance_as_ref_const(vm));
}
static inline void wasm_instance_set_host_info(wasm_instance_t *vm, void *data) {
    wasm_ref_set_host_info(wasm_instance_as_ref(vm), data);
}
static inline void wasm_instance_set_host_info_with_finalizer(wasm_instance_t *vm, void *data, void (*drop)(void *)) {
    wasm_ref_set_host_info_with_finalizer(wasm_instance_as_ref(vm), data, drop);
}
#define IGATA_HOST_INFO(name) \
static inline void *wasm_##name##_get_host_info(const wasm_##name##_t *h) { \
    return wasm_ref_get_host_info(h); \
} \
static inline void wasm_##name##_set_host_info(wasm_##name##_t *h, void *data) { \
    wasm_ref_set_host_info(h, data); \
} \
static inline void wasm_##name##_set_host_info_with_finalizer(wasm_##name##_t *h, void *data, void (*drop)(void *)) { \
    wasm_ref_set_host_info_with_finalizer(h, data, drop); \
}
IGATA_HOST_INFO(foreign)
IGATA_HOST_INFO(func)
IGATA_HOST_INFO(global)
IGATA_HOST_INFO(memory)
IGATA_HOST_INFO(table)
IGATA_HOST_INFO(tag)
IGATA_HOST_INFO(extern)
#undef IGATA_HOST_INFO

/* A module or trap begins with its identity. Copy and delete on a
 * generic reference preserve the complete enclosing object. */
#define IGATA_OBJECT_REF(name, tag) \
static inline wasm_ref_t *wasm_##name##_as_ref(wasm_##name##_t *obj) { \
    return obj ? &obj->identity : NULL; \
} \
static inline const wasm_ref_t *wasm_##name##_as_ref_const(const wasm_##name##_t *obj) { \
    return obj ? &obj->identity : NULL; \
} \
static inline wasm_##name##_t *wasm_ref_as_##name(wasm_ref_t *r) { \
    return r && r->kind == tag ? (wasm_##name##_t *)r : NULL; \
} \
static inline const wasm_##name##_t *wasm_ref_as_##name##_const(const wasm_ref_t *r) { \
    return r && r->kind == tag ? (const wasm_##name##_t *)r : NULL; \
} \
static inline bool wasm_##name##_same(const wasm_##name##_t *a, const wasm_##name##_t *b) { \
    return wasm_ref_same(wasm_##name##_as_ref_const(a), wasm_##name##_as_ref_const(b)); \
} \
static inline void *wasm_##name##_get_host_info(const wasm_##name##_t *obj) { \
    return wasm_ref_get_host_info(wasm_##name##_as_ref_const(obj)); \
} \
static inline void wasm_##name##_set_host_info(wasm_##name##_t *obj, void *data) { \
    wasm_ref_set_host_info(wasm_##name##_as_ref(obj), data); \
} \
static inline void wasm_##name##_set_host_info_with_finalizer(wasm_##name##_t *obj, void *data, void (*drop)(void *)) { \
    wasm_ref_set_host_info_with_finalizer(wasm_##name##_as_ref(obj), data, drop); \
}
IGATA_OBJECT_REF(module, IGATA_MODULE_REF)
IGATA_OBJECT_REF(trap, IGATA_TRAP_REF)
#undef IGATA_OBJECT_REF
