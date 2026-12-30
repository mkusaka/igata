/* Store-independent descriptors. Copies own all of their storage, including
 * the signature of a tag and the bytes of module and field names. */
static inline wasm_externtype_t *wasm_extern_type(const wasm_extern_t *item) {
    switch (wasm_extern_kind(item)) {
        case WASM_EXTERN_FUNC: return wasm_func_type(item);
        case WASM_EXTERN_GLOBAL: return wasm_global_type(item);
        case WASM_EXTERN_MEMORY: return wasm_memory_type(item);
        case WASM_EXTERN_TABLE: return wasm_table_type(item);
        case WASM_EXTERN_TAG: return wasm_tag_type(item);
        default: return NULL;
    }
}
static inline wasm_externkind_t wasm_externtype_kind(const wasm_externtype_t *t) { return t->kind; }
static inline void wasm_externtype_delete(wasm_externtype_t *t) { wasm_tagtype_delete(t); }
#define wasm_externtype_copy wasm_functype_copy
#define wasm_tabletype_copy wasm_functype_copy
#define wasm_memorytype_copy wasm_functype_copy
#define wasm_globaltype_copy wasm_functype_copy
#define wasm_tagtype_copy wasm_functype_copy

#define IGATA_TYPE_CAST(name, k) \
static inline wasm_##name##type_t *wasm_externtype_as_##name##type(wasm_externtype_t *t) { \
    return t && t->kind == k ? t : NULL; \
} \
static inline const wasm_##name##type_t *wasm_externtype_as_##name##type_const(const wasm_externtype_t *t) { \
    return t && t->kind == k ? t : NULL; \
} \
static inline wasm_externtype_t *wasm_##name##type_as_externtype(wasm_##name##type_t *t) { return t; } \
static inline const wasm_externtype_t *wasm_##name##type_as_externtype_const(const wasm_##name##type_t *t) { return t; }
IGATA_TYPE_CAST(func, WASM_EXTERN_FUNC)
IGATA_TYPE_CAST(global, WASM_EXTERN_GLOBAL)
IGATA_TYPE_CAST(table, WASM_EXTERN_TABLE)
IGATA_TYPE_CAST(memory, WASM_EXTERN_MEMORY)
IGATA_TYPE_CAST(tag, WASM_EXTERN_TAG)
#undef IGATA_TYPE_CAST

static inline wasm_globaltype_t *wasm_globaltype_new(wasm_valtype_t *v, wasm_mutability_t mode) {
    if (!v) return NULL;
    wasm_globaltype_t *t = (wasm_globaltype_t *)calloc(1, sizeof *t);
    if (t) { t->kind = WASM_EXTERN_GLOBAL; t->value = *v; t->writable = mode; }
    wasm_valtype_delete(v);
    return t;
}
static inline wasm_memorytype_t *wasm_memorytype_new(const wasm_limits_t *limits) {
    if (!limits || limits->min > limits->max) return NULL;
    wasm_memorytype_t *t = (wasm_memorytype_t *)calloc(1, sizeof *t);
    if (t) { t->kind = WASM_EXTERN_MEMORY; t->limits = *limits; t->page_log2 = 16; }
    return t;
}
static inline wasm_tabletype_t *wasm_tabletype_new(wasm_valtype_t *v, const wasm_limits_t *limits) {
    wasm_tabletype_t *t = v && wasm_valtype_is_ref(v) ? wasm_memorytype_new(limits) : NULL;
    if (t) { t->kind = WASM_EXTERN_TABLE; t->element = *v; }
    wasm_valtype_delete(v);
    return t;
}

typedef struct { wasm_name_t module, name; wasm_externtype_t *type; } wasm_importtype_t;
typedef wasm_importtype_t wasm_exporttype_t;
static inline wasm_importtype_t *wasm_importtype_new(wasm_name_t *module, wasm_name_t *name, wasm_externtype_t *type) {
    wasm_importtype_t *t = type ? (wasm_importtype_t *)malloc(sizeof *t) : NULL;
    if (t) {
        t->module = *module;
        t->name = *name;
        t->type = type;
        wasm_name_new_empty(module);
        wasm_name_new_empty(name);
    } else {
        wasm_name_delete(module);
        wasm_name_delete(name);
        wasm_externtype_delete(type);
    }
    return t;
}
static inline wasm_exporttype_t *wasm_exporttype_new(wasm_name_t *name, wasm_externtype_t *type) {
    wasm_name_t module;
    wasm_name_new_empty(&module);
    return wasm_importtype_new(&module, name, type);
}
static inline void wasm_importtype_delete(wasm_importtype_t *t) {
    if (!t) return;
    wasm_name_delete(&t->module);
    wasm_name_delete(&t->name);
    wasm_externtype_delete(t->type);
    free(t);
}
static inline wasm_importtype_t *wasm_importtype_copy(const wasm_importtype_t *t) {
    if (!t) return NULL;
    wasm_name_t module, name;
    wasm_name_copy(&module, &t->module);
    wasm_name_copy(&name, &t->name);
    bool ok = module.size == t->module.size && name.size == t->name.size;
    return wasm_importtype_new(&module, &name, ok ? wasm_externtype_copy(t->type) : NULL);
}
static inline const wasm_name_t *wasm_importtype_module(const wasm_importtype_t *t) { return &t->module; }
static inline const wasm_name_t *wasm_importtype_name(const wasm_importtype_t *t) { return &t->name; }
static inline const wasm_externtype_t *wasm_importtype_type(const wasm_importtype_t *t) { return t->type; }
#define wasm_exporttype_copy wasm_importtype_copy
#define wasm_exporttype_delete wasm_importtype_delete
#define wasm_exporttype_name wasm_importtype_name
#define wasm_exporttype_type wasm_importtype_type

#define IGATA_TYPE_VECTOR(n) \
typedef struct { size_t size; wasm_##n##_t **data; } wasm_##n##_vec_t; \
static inline void wasm_##n##_vec_new_empty(wasm_##n##_vec_t *v) { v->data = NULL; v->size = 0; } \
static inline void wasm_##n##_vec_new_uninitialized(wasm_##n##_vec_t *v, size_t count) { \
    v->data = count ? (wasm_##n##_t **)calloc(count, sizeof *v->data) : NULL; \
    v->size = v->data ? count : 0; \
} \
static inline void wasm_##n##_vec_new(wasm_##n##_vec_t *v, size_t count, wasm_##n##_t *const items[]) { \
    wasm_##n##_vec_new_uninitialized(v, count); \
    if (v->size) memcpy(v->data, items, count * sizeof *items); \
} \
static inline void wasm_##n##_vec_delete(wasm_##n##_vec_t *v) { \
    for (size_t i = 0; i < v->size; ++i) wasm_##n##_delete(v->data[i]); \
    free(v->data); wasm_##n##_vec_new_empty(v); \
} \
static inline void wasm_##n##_vec_copy(wasm_##n##_vec_t *out, const wasm_##n##_vec_t *v) { \
    wasm_##n##_vec_new_uninitialized(out, v->size); \
    for (size_t i = 0; i < out->size; ++i) { \
        out->data[i] = wasm_##n##_copy(v->data[i]); \
        if (!out->data[i]) { wasm_##n##_vec_delete(out); return; } \
    } \
}
IGATA_TYPE_VECTOR(functype)
IGATA_TYPE_VECTOR(globaltype)
IGATA_TYPE_VECTOR(tabletype)
IGATA_TYPE_VECTOR(memorytype)
IGATA_TYPE_VECTOR(tagtype)
IGATA_TYPE_VECTOR(externtype)
IGATA_TYPE_VECTOR(importtype)
IGATA_TYPE_VECTOR(exporttype)
#undef IGATA_TYPE_VECTOR

static inline void wasm_module_imports(const wasm_module_t *m, wasm_importtype_vec_t *out) {
    wasm_importtype_vec_new_uninitialized(out, m ? igata_import_count() : 0);
    for (size_t i = 0; i < out->size; ++i) {
        const igata_import_t *item = &igata_imports[i];
        const igata_signature_t *sig = &item->signature;
        wasm_name_t module, name;
        wasm_name_new(&module, item->module_len, item->module);
        wasm_name_new(&name, sig->len, sig->name);
        bool ok = module.size == item->module_len && name.size == sig->len;
        wasm_externtype_t *type = NULL;
        if (ok && item->kind == WASM_EXTERN_GLOBAL)
            type = wasm_globaltype_new(wasm_valtype_new((wasm_valkind_t)sig->results[0]), item->writable);
        else if (ok && item->kind == WASM_EXTERN_TABLE) {
            type = wasm_tabletype_new(wasm_valtype_new((wasm_valkind_t)sig->results[0]), &item->limits);
            if (type) type->flags = item->flags;
        } else if (ok && item->kind == WASM_EXTERN_MEMORY) {
            type = wasm_memorytype_new(&item->limits);
            if (type) { type->flags = item->flags; type->page_log2 = item->page_log2; }
        } else if (ok && item->kind == WASM_EXTERN_TAG) {
            type = wasm_tagtype_new(igata_signature_type(sig));
        } else if (ok) type = igata_signature_type(sig);
        out->data[i] = wasm_importtype_new(&module, &name, type);
        if (!out->data[i]) { wasm_importtype_vec_delete(out); return; }
    }
}
static inline void wasm_module_exports(const wasm_module_t *m, wasm_exporttype_vec_t *out) {
    wasm_exporttype_vec_new_uninitialized(out, m ? IGATA_EXPORT_COUNT : 0);
    for (size_t i = 0; i < out->size; ++i) {
        const igata_signature_t *sig = &igata_exports[i];
        wasm_name_t name;
        wasm_name_new(&name, sig->len, sig->name);
        wasm_extern_t item;
        igata_init_handle(&item, 0, i);
        out->data[i] = wasm_exporttype_new(&name, name.size == sig->len ? wasm_extern_type(&item) : NULL);
        if (!out->data[i]) { wasm_exporttype_vec_delete(out); return; }
    }
}
