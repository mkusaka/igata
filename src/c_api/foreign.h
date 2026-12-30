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

static inline igata_host_info_t *igata_info(const wasm_ref_t *r, bool create) {
    if (!r || !r->store) return NULL;
    wasm_externkind_t kind = wasm_extern_kind(r);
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
