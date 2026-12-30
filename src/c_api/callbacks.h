/* Callbacks and guest-local external objects need store roots whenever
 * references cross an instance boundary. The upper six bits distinguish
 * opaque guest objects from native foreign values and callbacks. */
static inline bool igata_signature_matches(const igata_signature_t *, const wasm_functype_t *);
static inline wasm_trap_t *igata_native_dispatch(void *, const wasm_val_vec_t *, wasm_val_vec_t *);
static inline wasm_trap_t *igata_guest_dispatch(void *, const wasm_val_vec_t *, wasm_val_vec_t *);
static inline bool igata_signatures_equal(const igata_signature_t *a, const igata_signature_t *b) {
    return a->inputs == b->inputs && a->outputs == b->outputs &&
        (!a->inputs || !memcmp(a->params, b->params, a->inputs)) &&
        (!a->outputs || !memcmp(a->results, b->results, a->outputs));
}
static inline wasm_func_t *igata_callback_at(wasm_store_t *store, uint64_t token) {
    uint32_t slot = (uint32_t)token;
    if (!store || slot >= store->count) return NULL;
    const igata_callback_entry_t *entry = &store->callbacks[slot];
    if (entry->token != token || (!entry->ref->native && !entry->ref->instance)) return NULL;
    return entry->ref;
}
static inline bool igata_register_callback(wasm_store_t *s, const wasm_func_t *f, uint64_t *out) {
    if (!s || f->store != s || sizeof(uintptr_t) < 8) return false;
    if (f->native && f->native->token) {
        *out = f->native->token;
        return true;
    }
    size_t i = 0;
    const size_t n = sizeof igata_callbacks / sizeof igata_callbacks[0] - 1;
    if (f->native) {
        while (i != n && !igata_signature_matches(&igata_callbacks[i], f->native->type)) ++i;
    } else {
        const igata_signature_t *sig = f->kind == WASM_FUNCREF ? igata_function_signature(f) : NULL;
        if ((!sig && f->kind != WASM_EXTERNREF) || !f->id) return false;
        /* Aliased exports and repeated conversions share the same token. */
        for (size_t k = 0; k < s->count; ++k) {
            wasm_func_t *entry = s->callbacks[k].ref;
            if (!entry->native && entry->kind == f->kind && entry->id == f->id && entry->raw == f->raw) {
                *out = s->callbacks[k].token;
                return true;
            }
        }
        while (sig && i != n && !igata_signatures_equal(&igata_callbacks[i], sig)) ++i;
    }
    /* An unmatched callback can round trip through a funcref slot.
     * Its out-of-range type ordinal fails indirect call validation. */
    if (i >= UINT32_C(0x8000000) || s->count > UINT32_MAX) return false;
    if (s->count == s->capacity) {
        if (s->capacity > SIZE_MAX / (2 * sizeof *s->callbacks)) return false;
        size_t cap = s->capacity ? s->capacity * 2 : 4;
        void *entries = realloc(s->callbacks, cap * sizeof *s->callbacks);
        if (!entries) return false;
        s->callbacks = (igata_callback_entry_t *)entries;
        s->capacity = cap;
    }
    wasm_func_t *owned = wasm_extern_copy(f);
    if (!owned) return false;
    uint64_t token = f->kind == WASM_EXTERNREF ?
        (UINT64_C(0x3400000000000000) | (uint64_t)s->count) :
        (UINT64_C(0x3800000000000000) | ((uint64_t)i << 32) | (uint64_t)s->count);
    s->callbacks[s->count].ref = owned;
    s->callbacks[s->count++].token = token;
    if (f->native) f->native->token = token;
    *out = token;
    return true;
}
