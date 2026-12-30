/* A store uses the generated archive's sole compiled module. */
#define WASM_EMPTY_VEC {0, NULL}
#define WASM_ARRAY_VEC(a) {sizeof(a) / sizeof((a)[0]), (a)}
typedef igata_limits_t wasm_config_t;
typedef struct { igata_limits_t limits; } wasm_engine_t;
typedef struct { const uint8_t *image; } wasm_shared_module_t;
const uint8_t *igata_abi_module(void);
size_t igata_abi_module_size(void);

static inline wasm_config_t *wasm_config_new(void) {
    wasm_config_t *c = (wasm_config_t *)malloc(sizeof *c);
    if (c) *c = igata_limits_default();
    return c;
}
static inline void wasm_config_delete(wasm_config_t *c) { free(c); }
static inline wasm_engine_t *wasm_engine_new_with_config(wasm_config_t *c) {
    if (!c) return NULL;
    wasm_engine_t *e = (wasm_engine_t *)malloc(sizeof *e);
    if (e) e->limits = *c;
    wasm_config_delete(c);
    return e;
}
static inline wasm_engine_t *wasm_engine_new(void) { return wasm_engine_new_with_config(wasm_config_new()); }
static inline void wasm_engine_delete(wasm_engine_t *e) { free(e); }
static inline wasm_store_t *wasm_store_new(wasm_engine_t *e) {
    if (!e) return NULL;
    wasm_store_t *s = (wasm_store_t *)calloc(1, sizeof *s);
    if (s) { s->limits = e->limits; s->info = NULL; s->instances = NULL; }
    return s;
}
static inline void wasm_store_delete(wasm_store_t *s) {
    if (!s) return;
    for (size_t i = 0; i < s->count; ++i) wasm_extern_delete(s->callbacks[i]);
    free(s->callbacks);
    while (s->info) {
        igata_host_info_t *item = s->info;
        s->info = item->next;
        if (item->finalize) item->finalize(item->data);
        free(item);
    }
    free(s);
}

static inline void wasm_byte_vec_new_empty(wasm_byte_vec_t *v) { v->data = NULL; v->size = 0; }
static inline void wasm_byte_vec_new_uninitialized(wasm_byte_vec_t *v, size_t n) {
    v->data = n ? (byte_t *)malloc(n) : NULL;
    v->size = v->data ? n : 0;
}
static inline void wasm_byte_vec_new(wasm_byte_vec_t *v, size_t n, const byte_t *data) {
    wasm_byte_vec_new_uninitialized(v, n);
    if (v->size) memcpy(v->data, data, n);
}
static inline void wasm_byte_vec_copy(wasm_byte_vec_t *v, const wasm_byte_vec_t *src) {
    wasm_byte_vec_new(v, src->size, src->data);
}
#define wasm_name_new wasm_byte_vec_new
#define wasm_name_new_empty wasm_byte_vec_new_empty
#define wasm_name_new_uninitialized wasm_byte_vec_new_uninitialized
#define wasm_name_copy wasm_byte_vec_copy
#define wasm_name_delete wasm_byte_vec_delete
static inline void wasm_name_new_from_string(wasm_name_t *v, const char *name) {
    wasm_byte_vec_new(v, strlen(name), name);
}
static inline void wasm_name_new_from_string_nt(wasm_name_t *v, const char *name) {
    wasm_byte_vec_new(v, strlen(name) + 1, name);
}
static inline wasm_trap_t *wasm_trap_new(wasm_store_t *store, const wasm_message_t *message) {
    if (!store || !message) return NULL;
    wasm_trap_t *t = igata_trap(4);
    if (t->owned) { t->identity.store = store; wasm_byte_vec_copy(&t->text, message); }
    return t;
}
static inline wasm_trap_t *wasm_trap_copy(const wasm_trap_t *src) {
    if (!src) return NULL;
    wasm_trap_t *t = igata_trap(src->code);
    if (t->owned) {
        t->identity = src->identity;
        t->tag = src->tag;
        t->owner = src->owner;
        wasm_byte_vec_copy(&t->text, &src->text);
        wasm_frame_vec_copy(&t->trace, &src->trace);
        wasm_val_vec_copy(&t->payload, &src->payload);
        if (t->payload.size != src->payload.size) { wasm_trap_delete(t); return igata_trap(10); }
    }
    return t;
}
static inline wasm_module_t *igata_module_new(wasm_store_t *store) {
    if (!store) return NULL;
    igata_status_t key = igata_abi_identity();
    if (key.error) return NULL;
    wasm_module_t *m = (wasm_module_t *)calloc(1, sizeof *m);
    if (m) {
        m->identity.store = store;
        m->identity.raw = key.value;
        m->identity.index = SIZE_MAX;
        m->identity.kind = IGATA_MODULE_REF;
    }
    return m;
}
static inline void wasm_module_delete(wasm_module_t *m) { free(m); }
static inline wasm_module_t *wasm_module_copy(const wasm_module_t *m) {
    if (!m) return NULL;
    wasm_module_t *copy = (wasm_module_t *)malloc(sizeof *copy);
    if (copy) *copy = *m;
    return copy;
}
/* Bound the length decoder by the current section when reading its name. */
static inline bool igata_read_u32(const uint8_t *bytes, size_t *at, size_t end, uint32_t *out) {
    uint32_t n = 0;
    for (unsigned shift = 0;; shift += 7) {
        if (*at == end) return false;
        uint8_t b = bytes[(*at)++];
        if (shift == 28 && b > 15) return false;
        n |= (uint32_t)(b & 127) << shift;
        if (b < 128) { *out = n; return true; }
    }
}
static inline bool igata_custom_name(const uint8_t *bytes, size_t at, size_t end) {
    uint32_t n;
    if (!igata_read_u32(bytes, &at, end, &n) || n > end - at) return false;
    end = at + n;
    while (at < end) {
        uint8_t first = bytes[at++];
        if (first < 128) continue;
        if (first < 0xc2 || first > 0xf4) return false;
        unsigned count = first < 0xe0 ? 1 : first < 0xf0 ? 2 : 3;
        if (count > end - at) return false;
        uint8_t next = bytes[at];
        if ((first == 0xe0 && next < 0xa0) || (first == 0xed && next >= 0xa0) ||
            (first == 0xf0 && next < 0x90) || (first == 0xf4 && next >= 0x90)) return false;
        for (unsigned i = 0; i < count; ++i)
            if ((bytes[at++] & 0xc0) != 0x80) return false;
    }
    return true;
}
static inline bool wasm_module_validate(wasm_store_t *store, const wasm_byte_vec_t *input) {
    if (!store || !input || !input->data || input->size < 8) return false;
    const uint8_t *bytes = (const uint8_t *)input->data;
    const uint8_t *image = igata_abi_module();
    size_t size = igata_abi_module_size(), at = 8, matched = 8;
    if (size < 8 || memcmp(bytes, image, 8)) return false;
    while (at < input->size) {
        size_t start = at;
        uint8_t id = bytes[at++];
        uint32_t n;
        if (!igata_read_u32(bytes, &at, input->size, &n) || n > input->size - at) return false;
        if (id == 0 && !igata_custom_name(bytes, at, at + n)) return false;
        at += n;
        if (id != 0) {
            size_t length = at - start;
            if (length > size - matched || memcmp(bytes + start, image + matched, length)) return false;
            matched += length;
        }
    }
    return matched == size;
}
static inline wasm_module_t *wasm_module_new(wasm_store_t *s, const wasm_byte_vec_t *b) {
    return wasm_module_validate(s, b) ? igata_module_new(s) : NULL;
}
static inline void wasm_module_serialize(const wasm_module_t *m, wasm_byte_vec_t *out) {
    if (m) wasm_byte_vec_new(out, igata_abi_module_size(), (const byte_t *)igata_abi_module());
    else wasm_byte_vec_new_empty(out);
}
static inline wasm_module_t *wasm_module_deserialize(wasm_store_t *s, const wasm_byte_vec_t *b) {
    return wasm_module_new(s, b);
}
static inline wasm_shared_module_t *wasm_module_share(const wasm_module_t *m) {
    if (!m) return NULL;
    wasm_shared_module_t *shared = (wasm_shared_module_t *)malloc(sizeof *shared);
    if (shared) shared->image = igata_abi_module();
    return shared;
}
static inline wasm_module_t *wasm_module_obtain(wasm_store_t *s, const wasm_shared_module_t *shared) {
    return shared && shared->image == igata_abi_module() ? igata_module_new(s) : NULL;
}
static inline void wasm_shared_module_delete(wasm_shared_module_t *s) { free(s); }

static inline wasm_valtype_t *wasm_valtype_new(wasm_valkind_t kind) {
    wasm_valtype_t *t = (wasm_valtype_t *)malloc(sizeof *t);
    if (t) t->kind = kind;
    return t;
}
static inline wasm_valtype_t *wasm_valtype_copy(const wasm_valtype_t *t) {
    return t ? wasm_valtype_new(t->kind) : NULL;
}
static inline void wasm_valtype_delete(wasm_valtype_t *t) { free(t); }
static inline wasm_valtype_t *wasm_valtype_new_i32(void) { return wasm_valtype_new(WASM_I32); }
static inline wasm_valtype_t *wasm_valtype_new_i64(void) { return wasm_valtype_new(WASM_I64); }
static inline wasm_valtype_t *wasm_valtype_new_f32(void) { return wasm_valtype_new(WASM_F32); }
static inline wasm_valtype_t *wasm_valtype_new_f64(void) { return wasm_valtype_new(WASM_F64); }
static inline wasm_valtype_t *wasm_valtype_new_funcref(void) { return wasm_valtype_new(WASM_FUNCREF); }
static inline wasm_valtype_t *wasm_valtype_new_externref(void) { return wasm_valtype_new(WASM_EXTERNREF); }
static inline bool wasm_valkind_is_num(wasm_valkind_t k) { return k < WASM_EXTERNREF; }
static inline bool wasm_valkind_is_ref(wasm_valkind_t k) { return k >= WASM_EXTERNREF; }
static inline bool wasm_valtype_is_num(const wasm_valtype_t *v) { return wasm_valkind_is_num(v->kind); }
static inline bool wasm_valtype_is_ref(const wasm_valtype_t *v) { return wasm_valkind_is_ref(v->kind); }

static inline void wasm_valtype_vec_new_empty(wasm_valtype_vec_t *v) { v->size = 0; v->data = NULL; }
static inline void wasm_valtype_vec_new_uninitialized(wasm_valtype_vec_t *v, size_t count) {
    v->data = count ? (wasm_valtype_t **)calloc(count, sizeof *v->data) : NULL;
    v->size = v->data ? count : 0;
}
static inline void wasm_valtype_vec_new(wasm_valtype_vec_t *v, size_t n, wasm_valtype_t *const data[]) {
    wasm_valtype_vec_new_uninitialized(v, n);
    if (v->size) memcpy(v->data, data, n * sizeof *v->data);
}
static inline void wasm_valtype_vec_delete(wasm_valtype_vec_t *v) {
    for (size_t i = 0; i < v->size; ++i) wasm_valtype_delete(v->data[i]);
    free(v->data); wasm_valtype_vec_new_empty(v);
}
static inline void wasm_valtype_vec_copy(wasm_valtype_vec_t *out, const wasm_valtype_vec_t *v) {
    wasm_valtype_vec_new_uninitialized(out, v->size);
    for (size_t i = 0; i < out->size; ++i) {
        out->data[i] = wasm_valtype_copy(v->data[i]);
        if (!out->data[i]) { wasm_valtype_vec_delete(out); return; }
    }
}
static inline void wasm_extern_vec_new_empty(wasm_extern_vec_t *v) { v->size = 0; v->data = NULL; }
static inline void wasm_extern_vec_new_uninitialized(wasm_extern_vec_t *v, size_t count) {
    v->data = count ? (wasm_extern_t **)calloc(count, sizeof *v->data) : NULL;
    v->size = v->data ? count : 0;
}
static inline void wasm_extern_vec_new(wasm_extern_vec_t *v, size_t n, wasm_extern_t *const data[]) {
    wasm_extern_vec_new_uninitialized(v, n);
    if (v->size) memcpy(v->data, data, n * sizeof *v->data);
}
static inline void wasm_extern_vec_copy(wasm_extern_vec_t *out, const wasm_extern_vec_t *v) {
    wasm_extern_vec_new_uninitialized(out, v->size);
    for (size_t i = 0; i < out->size; ++i) {
        out->data[i] = wasm_extern_copy(v->data[i]);
        if (!out->data[i]) { wasm_extern_vec_delete(out); return; }
    }
}
static inline wasm_functype_t *wasm_functype_new(wasm_valtype_vec_t *params, wasm_valtype_vec_t *results) {
    size_t p = params->size, r = results->size;
    wasm_functype_t *t = p <= 64 && r <= 64 ? (wasm_functype_t *)calloc(1, sizeof *t) : NULL;
    if (t) {
        t->params.size = p; t->params.data = t->refs;
        t->results.size = r; t->results.data = t->refs + p;
        for (size_t i = 0; i < p + r; ++i) {
            const wasm_valtype_t *v = i < p ? params->data[i] : results->data[i-p];
            if (!v) { free(t); t = NULL; break; }
            t->kinds[i] = *v;
            t->refs[i] = &t->kinds[i];
        }
    }
    wasm_valtype_vec_delete(params);
    wasm_valtype_vec_delete(results);
    return t;
}
static inline wasm_functype_t *igata_functype_take(size_t p, size_t r, wasm_valtype_t **items) {
    wasm_valtype_vec_t args, results;
    wasm_valtype_vec_new(&args, p, items);
    wasm_valtype_vec_new(&results, r, items ? items + p : NULL);
    if (args.size != p || results.size != r) {
        free(args.data); free(results.data);
        for (size_t i = 0; i < p + r; ++i) wasm_valtype_delete(items[i]);
        return NULL;
    }
    return wasm_functype_new(&args, &results);
}
static inline wasm_functype_t *wasm_functype_new_0_0(void) {
    return igata_functype_take(0, 0, NULL);
}
static inline wasm_functype_t *wasm_functype_new_0_1(wasm_valtype_t *a0) {
    wasm_valtype_t *items[] = {a0};
    return igata_functype_take(0, 1, items);
}
static inline wasm_functype_t *wasm_functype_new_0_2(wasm_valtype_t *a0, wasm_valtype_t *a1) {
    wasm_valtype_t *items[] = {a0, a1};
    return igata_functype_take(0, 2, items);
}
static inline wasm_functype_t *wasm_functype_new_1_0(wasm_valtype_t *a0) {
    wasm_valtype_t *items[] = {a0};
    return igata_functype_take(1, 0, items);
}
static inline wasm_functype_t *wasm_functype_new_1_1(wasm_valtype_t *a0, wasm_valtype_t *a1) {
    wasm_valtype_t *items[] = {a0, a1};
    return igata_functype_take(1, 1, items);
}
static inline wasm_functype_t *wasm_functype_new_1_2(wasm_valtype_t *a0, wasm_valtype_t *a1, wasm_valtype_t *a2) {
    wasm_valtype_t *items[] = {a0, a1, a2};
    return igata_functype_take(1, 2, items);
}
static inline wasm_functype_t *wasm_functype_new_2_0(wasm_valtype_t *a0, wasm_valtype_t *a1) {
    wasm_valtype_t *items[] = {a0, a1};
    return igata_functype_take(2, 0, items);
}
static inline wasm_functype_t *wasm_functype_new_2_1(wasm_valtype_t *a0, wasm_valtype_t *a1, wasm_valtype_t *a2) {
    wasm_valtype_t *items[] = {a0, a1, a2};
    return igata_functype_take(2, 1, items);
}
static inline wasm_functype_t *wasm_functype_new_2_2(wasm_valtype_t *a0, wasm_valtype_t *a1, wasm_valtype_t *a2, wasm_valtype_t *a3) {
    wasm_valtype_t *items[] = {a0, a1, a2, a3};
    return igata_functype_take(2, 2, items);
}
static inline wasm_functype_t *wasm_functype_new_3_0(wasm_valtype_t *a0, wasm_valtype_t *a1, wasm_valtype_t *a2) {
    wasm_valtype_t *items[] = {a0, a1, a2};
    return igata_functype_take(3, 0, items);
}
static inline wasm_functype_t *wasm_functype_new_3_1(wasm_valtype_t *a0, wasm_valtype_t *a1, wasm_valtype_t *a2, wasm_valtype_t *a3) {
    wasm_valtype_t *items[] = {a0, a1, a2, a3};
    return igata_functype_take(3, 1, items);
}
static inline wasm_functype_t *wasm_functype_new_3_2(wasm_valtype_t *a0, wasm_valtype_t *a1, wasm_valtype_t *a2, wasm_valtype_t *a3, wasm_valtype_t *a4) {
    wasm_valtype_t *items[] = {a0, a1, a2, a3, a4};
    return igata_functype_take(3, 2, items);
}

static inline wasm_global_t *wasm_global_new(wasm_store_t *store, const wasm_globaltype_t *type, const wasm_val_t *value) {
    if (!store || !type || type->kind != WASM_EXTERN_GLOBAL || !value ||
            type->value.kind != value->kind ||
            (value->kind > IGATA_V128 && !igata_ref_kind(value->kind))) return NULL;
    igata_packet_t p;
    p.words[0] = 0; p.high[0] = 0;
    if (!igata_pack(store, 0, &p, 0, value)) return NULL;
    wasm_global_t *g = (wasm_global_t *)calloc(1, sizeof *g);
    if (!g) return NULL;
    g->native = (igata_native_t *)calloc(1, sizeof *g->native);
    if (!g->native) { free(g); return NULL; }
    g->native->type = wasm_functype_copy(type);
    if (!g->native->type) { free(g->native); free(g); return NULL; }
    igata_words_t id = igata_abi_global(0, 0, p.words[0], p.high[0]);
    if (id.error) { free(g->native->type); free(g->native); free(g); return NULL; }
    g->raw = id.lo;
    g->index = SIZE_MAX;
    g->kind = WASM_EXTERNREF;
    g->native->refs = 1;
    g->native->store = store;
    g->store = store;
    return g;
}

static inline wasm_tag_t *igata_tag_new(wasm_store_t *store, const wasm_tagtype_t *type) {
    if (!store || !type || type->kind != WASM_EXTERN_TAG) return NULL;
    igata_status_t id = igata_abi_identity();
    if (id.error) return NULL;
    wasm_tag_t *t = (wasm_tag_t *)calloc(1, sizeof *t);
    if (!t) return NULL;
    t->native = (igata_native_t *)calloc(1, sizeof *t->native);
    if (!t->native) { free(t); return NULL; }
    t->native->type = wasm_functype_copy(type);
    if (!t->native->type) { free(t->native); free(t); return NULL; }
    t->raw = id.value;
    t->index = SIZE_MAX;
    t->kind = WASM_EXTERNREF;
    t->native->refs = 1;
    t->native->store = store;
    t->store = store;
    return t;
}
static inline wasm_table_t *wasm_table_new(wasm_store_t *store, const wasm_tabletype_t *type, wasm_ref_t *init) {
    uint64_t raw;
    if (!store || !type || type->kind != WASM_EXTERN_TABLE ||
            !igata_raw_ref(store, init ? init->id : 0, type->element.kind, init, &raw)) return NULL;
    wasm_table_t *t = (wasm_table_t *)calloc(1, sizeof *t);
    if (!t) return NULL;
    t->native = (igata_native_t *)calloc(1, sizeof *t->native);
    if (!t->native) { free(t); return NULL; }
    t->native->type = wasm_functype_copy(type);
    if (!t->native->type) { free(t->native); free(t); return NULL; }
    uint32_t max = type->limits.max;
    if (max > store->limits.max_table) max = store->limits.max_table;
    igata_words_t id = igata_abi_table(max, 1, type->limits.min,
        raw, init ? init->id : 0);
    if (id.error) { free(t->native->type); free(t->native); free(t); return NULL; }
    t->raw = id.lo;
    t->index = SIZE_MAX;
    t->kind = WASM_EXTERNREF;
    t->native->refs = 1;
    t->native->store = store;
    t->store = store;
    return t;
}

static inline wasm_memory_t *wasm_memory_new(wasm_store_t *store, const wasm_memorytype_t *type) {
    if (!store || !type || type->kind != WASM_EXTERN_MEMORY) return NULL;
    wasm_memory_t *m = (wasm_memory_t *)calloc(1, sizeof *m);
    if (!m) return NULL;
    m->native = (igata_native_t *)calloc(1, sizeof *m->native);
    if (!m->native) { free(m); return NULL; }
    m->native->type = wasm_functype_copy(type);
    if (!m->native->type) { free(m->native); free(m); return NULL; }
    uint32_t max = type->limits.max;
    if (!(type->flags & 2) && type->page_log2 == 16 && max > 65536u) max = 65536u;
    igata_status_t id = igata_abi_memory_new(type->limits.min, max, type->flags,
        type->page_log2, store->limits.max_pages);
    if (id.error) { free(m->native->type); free(m->native); free(m); return NULL; }
    m->id = m->raw = id.value;
    m->index = SIZE_MAX - 1;
    m->kind = WASM_EXTERNREF;
    m->native->refs = 1;
    m->native->store = store;
    m->store = store;
    return m;
}

static inline wasm_func_t *igata_native_new(wasm_store_t *store, const wasm_functype_t *type,
        wasm_func_callback_t plain, wasm_func_callback_with_env_t callback, void *env,
        void (*finalize)(void *)) {
    if (!store || !type || type->kind != WASM_EXTERN_FUNC || (!plain && !callback)) return NULL;
    igata_status_t key = igata_abi_identity();
    if (key.error) return NULL;
    wasm_func_t *f = (wasm_func_t *)calloc(1, sizeof *f);
    if (!f) return NULL;
    f->native = (igata_native_t *)malloc(sizeof *f->native);
    if (!f->native) { free(f); return NULL; }
    f->native->type = wasm_functype_copy(type);
    if (!f->native->type) { free(f->native); free(f); return NULL; }
    f->native->refs = 1;
    f->native->token = 0;
    f->native->plain = plain;
    f->native->callback = callback;
    f->native->env = env;
    f->native->finalize = finalize;
    f->native->store = store;
    f->store = store;
    f->index = SIZE_MAX;
    f->raw = key.value;
    f->kind = WASM_FUNCREF;
    return f;
}
static inline wasm_func_t *wasm_func_new(wasm_store_t *s, const wasm_functype_t *t, wasm_func_callback_t cb) {
    return igata_native_new(s, t, cb, NULL, NULL, NULL);
}
static inline wasm_func_t *wasm_func_new_with_env(wasm_store_t *s, const wasm_functype_t *t,
        wasm_func_callback_with_env_t cb, void *env, void (*finalize)(void *)) {
    return igata_native_new(s, t, NULL, cb, env, finalize);
}
static inline wasm_trap_t *igata_native_dispatch(void *context, const wasm_val_vec_t *args, wasm_val_vec_t *results) {
    igata_native_t *f = (igata_native_t *)context;
    const wasm_functype_t *type = f->type;
    if (type->params.size != args->size || type->results.size != results->size) return igata_trap(1);
    for (size_t i = 0; i < args->size; ++i) {
        const wasm_val_t *v = &args->data[i];
        if (v->kind != type->params.data[i]->kind) return igata_trap(1);
        if (igata_ref_kind(v->kind) && v->of.ref && v->of.ref->store != f->store) return igata_trap(2);
    }
    wasm_val_t temp[64];
    for (size_t i = 0; i < results->size; ++i) temp[i].kind = UINT8_MAX;
    wasm_val_vec_t out = {results->size, temp};
    wasm_trap_t *trap = f->plain ? f->plain(args, &out) : f->callback(f->env, args, &out);
    bool valid = !trap && out.data == temp && out.size == results->size;
    for (size_t i = 0; valid && i < out.size; ++i) {
        valid = temp[i].kind == type->results.data[i]->kind;
        if (valid && igata_ref_kind(temp[i].kind) && temp[i].of.ref)
            valid = temp[i].of.ref->store == f->store;
    }
    if (!valid) {
        igata_delete_values(temp, results->size);
        return trap ? trap : igata_trap(1);
    }
    if (out.size) memcpy(results->data, temp, out.size * sizeof *temp);
    return NULL;
}
static inline bool igata_signature_matches(const igata_signature_t *s, const wasm_functype_t *t) {
    if (s->inputs != t->params.size || s->outputs != t->results.size) return false;
    for (size_t i = 0; i < s->inputs; ++i)
        if ((wasm_valkind_t)s->params[i] != t->params.data[i]->kind) return false;
    for (size_t i = 0; i < s->outputs; ++i)
        if ((wasm_valkind_t)s->results[i] != t->results.data[i]->kind) return false;
    return true;
}
static inline wasm_trap_t *wasm_func_call(const wasm_func_t *, const wasm_val_vec_t *, wasm_val_vec_t *);
static inline wasm_trap_t *igata_guest_dispatch(void *context, const wasm_val_vec_t *args, wasm_val_vec_t *results) {
    return wasm_func_call((const wasm_func_t *)context, args, results);
}
static inline bool igata_import_matches(wasm_store_t *store, const igata_import_t *item, const wasm_extern_t *e) {
    if (!e || e->store != store || wasm_extern_kind(e) != item->kind) return false;
    if (item->kind == WASM_EXTERN_MEMORY || item->kind == WASM_EXTERN_GLOBAL ||
        item->kind == WASM_EXTERN_TAG) return e->native || e->instance;
    if (item->kind != WASM_EXTERN_FUNC) return e->native != NULL;
    if (e->native) return igata_signature_matches(&item->signature, e->native->type);
    const igata_signature_t *source = igata_function_signature(e);
    const igata_signature_t *target = &item->signature;
    return e->instance && source && source->inputs == target->inputs && source->outputs == target->outputs &&
        (!source->inputs || !memcmp(source->params, target->params, source->inputs)) &&
        (!source->outputs || !memcmp(source->results, target->results, source->outputs));
}
static inline wasm_instance_t *wasm_instance_new(wasm_store_t *s, const wasm_module_t *m,
        const wasm_extern_vec_t *imports, wasm_trap_t **trap) {
    if (trap) *trap = NULL;
    if (!s || !m || m->identity.store != s || !imports || imports->size != igata_import_count() ||
            (imports->size && !imports->data)) {
        if (trap) *trap = igata_trap(1);
        return NULL;
    }
    if (!imports->size) return igata_bind(s, s->limits, NULL, 0, trap);
    for (size_t i = 0; i < imports->size; ++i) {
        const wasm_extern_t *e = imports->data[i];
        const igata_import_t *item = &igata_imports[i];
        if (!igata_import_matches(s, item, e)) {
            if (trap) *trap = igata_trap(21);
            return NULL;
        }
    }
    wasm_extern_vec_t retained;
    wasm_extern_vec_copy(&retained, imports);
    igata_host_func_t *slots = (igata_host_func_t *)calloc(imports->size, sizeof *slots);
    if (!slots || retained.size != imports->size) {
        free(slots);
        wasm_extern_vec_delete(&retained);
        if (trap) *trap = igata_trap(10);
        return NULL;
    }
    for (size_t i = 0; i < imports->size; ++i) {
        if (igata_imports[i].kind != WASM_EXTERN_FUNC) {
            slots[i].env = retained.data[i];
        } else if (!retained.data[i]->native) {
            slots[i].callback = igata_guest_dispatch;
            slots[i].env = retained.data[i];
        } else {
            slots[i].callback = igata_native_dispatch;
            slots[i].env = retained.data[i]->native;
        }
    }
    wasm_instance_t *vm = igata_bind(s, s->limits, slots, imports->size, trap);
    free(slots);
    if (!vm) wasm_extern_vec_delete(&retained);
    else { vm->retained = retained.data; vm->count = retained.size; }
    return vm;
}
