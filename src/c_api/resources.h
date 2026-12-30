/* The kind tag is checked before casting. Casts borrow their input.
 * Copying produces an independently allocated handle to the same export. */
static inline bool wasm_extern_same(const wasm_extern_t *a, const wasm_extern_t *b) {
    if (a && b && (a->native || b->native)) return a->native == b->native;
    return a && b && a->id == b->id && a->raw == b->raw && wasm_extern_kind(a) == wasm_extern_kind(b);
}
#define IGATA_CAST(name, kind_) \
    static inline wasm_##name##_t *wasm_extern_as_##name(wasm_extern_t *e) { \
        return wasm_extern_kind(e) == kind_ ? e : NULL; \
    } \
    static inline const wasm_##name##_t *wasm_extern_as_##name##_const(const wasm_extern_t *e) { \
        return wasm_extern_kind(e) == kind_ ? e : NULL; \
    } \
    static inline wasm_extern_t *wasm_##name##_as_extern(wasm_##name##_t *e) { return e; } \
    static inline const wasm_extern_t *wasm_##name##_as_extern_const(const wasm_##name##_t *e) { return e; } \
    static inline void wasm_##name##_delete(wasm_##name##_t *e) { wasm_extern_delete(e); } \
    static inline wasm_##name##_t *wasm_##name##_copy(const wasm_##name##_t *e) { return wasm_extern_copy(e); } \
    static inline bool wasm_##name##_same(const wasm_##name##_t *a, const wasm_##name##_t *b) { \
        return wasm_extern_same(a, b); \
    }
IGATA_CAST(func, WASM_EXTERN_FUNC)
IGATA_CAST(global, WASM_EXTERN_GLOBAL)
IGATA_CAST(memory, WASM_EXTERN_MEMORY)
IGATA_CAST(table, WASM_EXTERN_TABLE)
IGATA_CAST(tag, WASM_EXTERN_TAG)
#undef IGATA_CAST

static inline wasm_functype_t *wasm_functype_copy(const wasm_functype_t *src) {
    if (!src) return NULL;
    wasm_functype_t *t = (wasm_functype_t *)malloc(sizeof *t);
    if (!t) return NULL;
    *t = *src;
    if (src->tag_signature) {
        t->tag_signature = wasm_functype_copy(src->tag_signature);
        if (!t->tag_signature) { free(t); return NULL; }
    }
    t->params.data = t->refs; t->results.data = t->refs + t->params.size;
    for (size_t i = 0; i < t->params.size + t->results.size; ++i) {
        t->refs[i] = &t->kinds[i];
    }
    return t;
}
static inline wasm_functype_t *wasm_func_type(const wasm_func_t *f) {
    if (f && f->native && wasm_extern_kind(f) == WASM_EXTERN_FUNC) return wasm_functype_copy(f->native->type);
    return wasm_extern_kind(f) == WASM_EXTERN_FUNC ? igata_signature_type(igata_function_signature(f)) : NULL;
}
typedef wasm_functype_t wasm_tagtype_t;
static inline wasm_tagtype_t *wasm_tagtype_new(wasm_functype_t *signature) {
    if (!signature) return NULL;
    wasm_tagtype_t *t = (wasm_tagtype_t *)calloc(1, sizeof *t);
    if (!t) { wasm_functype_delete(signature); return NULL; }
    t->kind = WASM_EXTERN_TAG;
    t->tag_signature = signature;
    return t;
}
static inline wasm_tagtype_t *wasm_tag_type(const wasm_tag_t *f) {
    if (f && f->native && wasm_extern_kind(f) == WASM_EXTERN_TAG) return wasm_functype_copy(f->native->type);
    return wasm_extern_kind(f) == WASM_EXTERN_TAG ? wasm_tagtype_new(igata_signature_type(&igata_exports[f->index])) : NULL;
}
static inline const wasm_functype_t *wasm_tagtype_functype(const wasm_tagtype_t *t) { return t->tag_signature; }
static inline void wasm_tagtype_delete(wasm_tagtype_t *t) { if (t) wasm_functype_delete(t->tag_signature); free(t); }

typedef wasm_externtype_t wasm_globaltype_t;
static inline wasm_globaltype_t *wasm_global_type(const wasm_global_t *g) {
    if (wasm_extern_kind(g) != WASM_EXTERN_GLOBAL) return NULL;
    if (g->native) return wasm_functype_copy(g->native->type);
    wasm_globaltype_t *t = (wasm_globaltype_t *)calloc(1, sizeof *t);
    if (t) {
        t->kind = WASM_EXTERN_GLOBAL;
        t->value.kind = igata_entities[g->index].value;
        t->writable = igata_entities[g->index].writable;
        t->flags = igata_entities[g->index].shared;
    }
    return t;
}
static inline const wasm_valtype_t *wasm_globaltype_content(const wasm_globaltype_t *t) { return &t->value; }
static inline wasm_mutability_t wasm_globaltype_mutability(const wasm_globaltype_t *t) { return t->writable; }
static inline bool igata_globaltype_is_shared(const wasm_globaltype_t *t) { return (t->flags & 1) != 0; }
static inline void wasm_globaltype_delete(wasm_globaltype_t *t) { free(t); }
static inline uint32_t igata_global_get(const wasm_global_t *g, wasm_val_t *out) {
    if (!out || wasm_extern_kind(g) != WASM_EXTERN_GLOBAL) return 1;
    bool ref = g->native && igata_ref_kind(g->native->type->value.kind);
    igata_words_t bits = g->native ? igata_abi_global(g->raw, ref ? 4 : 1, 0, 0) :
        igata_abi_resource(g->id, g->index, 0, 0, 0);
    if (bits.error) return bits.error;
    igata_packet_t p;
    p.words[0] = bits.lo; p.high[0] = bits.hi;
    out->kind = g->native ? g->native->type->value.kind : igata_entities[g->index].value;
    return igata_unpack(g->store, ref ? bits.hi : g->id, &p, 0, out) ? 0 : 10;
}
static inline uint32_t igata_global_set(wasm_global_t *g, const wasm_val_t *v) {
    if (!v || wasm_extern_kind(g) != WASM_EXTERN_GLOBAL) return 1;
    if (g->native) {
        if (!g->native->type->writable || v->kind != g->native->type->value.kind) return 1;
    } else if (v->kind != igata_entities[g->index].value) return 1;
    igata_packet_t p;
    p.words[0] = 0; p.high[0] = 0;
    if (g->native && igata_ref_kind(v->kind)) {
        const wasm_ref_t *r = v->of.ref;
        uint64_t owner = r ? r->id : 0;
        if ((r && r->store != g->store) || !igata_pack(g->store, owner, &p, 0, v)) return 2;
        return igata_abi_global(g->raw, 5, p.words[0], owner).error;
    }
    if (!igata_pack(g->store, g->id, &p, 0, v)) return 2;
    if (g->native) return igata_abi_global(g->raw, 2, p.words[0], p.high[0]).error;
    return igata_abi_resource(g->id, g->index, 1, p.words[0], p.high[0]).error;
}
static inline void wasm_global_get(const wasm_global_t *g, wasm_val_t *out) { (void)igata_global_get(g, out); }
static inline void wasm_global_set(wasm_global_t *g, const wasm_val_t *v) { (void)igata_global_set(g, v); }

typedef uint32_t wasm_memory_pages_t;
typedef uint32_t wasm_table_size_t;
typedef wasm_externtype_t wasm_memorytype_t;
typedef wasm_memorytype_t wasm_tabletype_t;
static inline wasm_memorytype_t *igata_limits_type(const wasm_extern_t *e) {
    if (e->native) return wasm_functype_copy(e->native->type);
    const igata_entity_t *info = &igata_entities[e->index];
    wasm_memorytype_t *t = (wasm_memorytype_t *)calloc(1, sizeof *t);
    if (t) {
        t->kind = info->kind;
        t->flags = info->shared | (info->wide << 1);
        t->page_log2 = info->page_log2;
        t->limits.min = info->min > UINT32_MAX ? UINT32_MAX : (uint32_t)info->min;
        t->limits.max = info->max > UINT32_MAX ? UINT32_MAX : (uint32_t)info->max;
        t->element.kind = info->value;
    }
    return t;
}
static inline wasm_memorytype_t *wasm_memory_type(const wasm_memory_t *m) {
    return wasm_extern_kind(m) == WASM_EXTERN_MEMORY ? igata_limits_type(m) : NULL;
}
static inline const wasm_limits_t *wasm_memorytype_limits(const wasm_memorytype_t *t) { return &t->limits; }
static inline void wasm_memorytype_delete(wasm_memorytype_t *t) { free(t); }
static inline wasm_memory_pages_t wasm_memory_size(const wasm_memory_t *m) {
    if (m->native) return (uint32_t)igata_abi_memory_control(m->raw, 0, 0).value;
    return (uint32_t)igata_abi_resource(m->id, m->index, 0, 0, 0).lo;
}
static inline bool wasm_memory_grow(wasm_memory_t *m, wasm_memory_pages_t delta) {
    if (m->native) return !igata_abi_memory_control(m->raw, 1, delta).error;
    return !igata_abi_resource(m->id, m->index, 1, delta, 0).error;
}
static inline size_t wasm_memory_data_size(const wasm_memory_t *m) {
    return (size_t)igata_abi_memory(m->id, m->index, 0, 0, 2, 0).value;
}
static inline byte_t *wasm_memory_data(wasm_memory_t *m) {
    if (m->native && (m->native->type->flags & 1)) return NULL;
    return (byte_t *)igata_abi_data(m->id, m->native ? SIZE_MAX : m->index);
}
static inline igata_status_t igata_memory_read_at(const wasm_memory_t *m, uint64_t offset, uint32_t n) {
    return igata_abi_memory(m->id, m->index, offset, n, 0, 0);
}
static inline igata_status_t igata_memory_write_at(wasm_memory_t *m, uint64_t offset, uint32_t n, uint64_t value) {
    return igata_abi_memory(m->id, m->index, offset, n, 1, value);
}

static inline wasm_tabletype_t *wasm_table_type(const wasm_table_t *t) {
    return wasm_extern_kind(t) == WASM_EXTERN_TABLE ? igata_limits_type(t) : NULL;
}
static inline const wasm_limits_t *wasm_tabletype_limits(const wasm_tabletype_t *t) { return &t->limits; }
static inline const wasm_valtype_t *wasm_tabletype_element(const wasm_tabletype_t *t) { return &t->element; }
static inline void wasm_tabletype_delete(wasm_tabletype_t *t) { free(t); }
static inline wasm_table_size_t wasm_table_size(const wasm_table_t *t) {
    if (t->native) return (uint32_t)igata_abi_table(t->raw, 2, 0, 0, 0).lo;
    return (uint32_t)igata_abi_resource(t->id, t->index, 0, 0, 0).lo;
}
static inline wasm_ref_t *wasm_func_as_ref(wasm_func_t *f) { return f; }
static inline const wasm_ref_t *wasm_func_as_ref_const(const wasm_func_t *f) { return f; }
static inline wasm_func_t *wasm_ref_as_func(wasm_ref_t *r) { return wasm_extern_as_func(r); }
static inline const wasm_func_t *wasm_ref_as_func_const(const wasm_ref_t *r) { return wasm_extern_as_func_const(r); }
static inline wasm_ref_t *wasm_ref_copy(const wasm_ref_t *r) { return wasm_extern_copy(r); }
static inline void wasm_ref_delete(wasm_ref_t *r) { wasm_extern_delete(r); }
static inline bool wasm_ref_same(const wasm_ref_t *a, const wasm_ref_t *b) {
    if (a && b && (a->native || b->native)) return a->native == b->native;
    return a == b || (a && b && a->id == b->id && a->raw == b->raw && a->kind == b->kind &&
        wasm_extern_kind(a) == wasm_extern_kind(b));
}
static inline wasm_ref_t *wasm_table_get(const wasm_table_t *t, wasm_table_size_t i) {
    if (wasm_extern_kind(t) != WASM_EXTERN_TABLE) return NULL;
    if (t->native) {
        igata_words_t value = igata_abi_table(t->raw, 3, i, 0, 0);
        return value.error ? NULL : igata_reference(t->store, value.hi, t->native->type->element.kind, value.lo);
    }
    igata_words_t v = igata_abi_resource(t->id, t->index, 1, i, 0);
    if (v.error || v.lo == UINT64_MAX) return NULL;
    return igata_reference(t->store, t->id, igata_entities[t->index].value, v.lo);
}
static inline bool igata_table_store(wasm_table_t *t, uint32_t op, uint32_t i, const wasm_ref_t *ref) {
    if (wasm_extern_kind(t) != WASM_EXTERN_TABLE) return false;
    if (t->native) {
        uint64_t owner = ref ? ref->id : 0;
        if (!igata_ref_valid(t->store, owner, t->native->type->element.kind, ref)) return false;
        return !igata_abi_table(t->raw, op + 2, i, ref ? ref->raw : UINT64_MAX, owner).error;
    }
    if (!igata_ref_valid(t->store, t->id, igata_entities[t->index].value, ref)) return false;
    return !igata_abi_resource(t->id, t->index, op, i, ref ? ref->raw : UINT64_MAX).error;
}
static inline bool wasm_table_set(wasm_table_t *t, wasm_table_size_t i, wasm_ref_t *ref) {
    return igata_table_store(t, 2, i, ref);
}
static inline bool wasm_table_grow(wasm_table_t *t, wasm_table_size_t delta, wasm_ref_t *init) {
    return igata_table_store(t, 3, delta, init);
}
