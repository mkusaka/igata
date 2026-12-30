/* Only callbacks that enter Wasm as first-class references need a store
 * root. Normal positional imports keep their instance-scoped lifetime.
 * The high five bits distinguish callbacks from other externals. */
static inline bool igata_signature_matches(const igata_signature_t *, const wasm_functype_t *);
static inline wasm_trap_t *igata_native_dispatch(void *, const wasm_val_vec_t *, wasm_val_vec_t *);
static inline wasm_func_t *igata_callback_at(wasm_store_t *store, uint64_t token) {
    uint32_t slot = (uint32_t)token;
    if (!store || slot >= store->count) return NULL;
    wasm_func_t *f = store->callbacks[slot];
    return f->native->token == token ? f : NULL;
}
static inline bool igata_register_callback(wasm_store_t *s, const wasm_func_t *f, uint64_t *out) {
    if (!s || f->store != s || sizeof(uintptr_t) < 8) return false;
    if (f->native->token) {
        *out = f->native->token;
        return true;
    }
    size_t i = 0;
    const size_t n = sizeof igata_callbacks / sizeof igata_callbacks[0] - 1;
    while (i != n && !igata_signature_matches(&igata_callbacks[i], f->native->type)) ++i;
    /* An unmatched callback can round trip through a funcref slot.
     * Its out-of-range type ordinal fails indirect call validation. */
    if (i >= UINT32_C(0x8000000) || s->count > UINT32_MAX) return false;
    if (s->count == s->capacity) {
        if (s->capacity > SIZE_MAX / (2 * sizeof *s->callbacks)) return false;
        size_t cap = s->capacity ? s->capacity * 2 : 4;
        void *entries = realloc(s->callbacks, cap * sizeof *s->callbacks);
        if (!entries) return false;
        s->callbacks = (wasm_ref_t **)entries;
        s->capacity = cap;
    }
    wasm_func_t *owned = wasm_extern_copy(f);
    if (!owned) return false;
    uint64_t token = UINT64_C(0x3800000000000000) | ((uint64_t)i << 32) | (uint64_t)s->count;
    s->callbacks[s->count++] = owned;
    f->native->token = token;
    *out = token;
    return true;
}
