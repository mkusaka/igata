/* Exceptions crossing a C callback boundary carry an owned copy. The
 * selected import determines the tag identity before the guest unwinds. */
static inline wasm_trap_t *igata_throw_values(const wasm_tag_t *tag, const wasm_val_vec_t *args) {
    if (!tag || wasm_extern_kind(tag) != WASM_EXTERN_TAG ||
            !args || (args->size && !args->data)) return igata_trap(23);
    const wasm_functype_t *type = tag->native ? tag->native->type->tag_signature : NULL;
    const igata_signature_t *sig = type ? NULL : &igata_exports[tag->index];
    if (type ? (type->params.size != args->size || type->results.size) :
               (sig->inputs != args->size || sig->outputs)) return igata_trap(23);
    for (size_t i = 0; i < args->size; ++i) {
        const wasm_val_t *v = &args->data[i];
        if (v->kind != (type ? type->params.data[i]->kind : (wasm_valkind_t)sig->params[i])) return igata_trap(23);
        if (igata_ref_kind(v->kind) && v->of.ref && v->of.ref->store != tag->store) return igata_trap(2);
    }
    wasm_trap_t *trap = igata_trap(24);
    if (trap->owned) {
        trap->identity.store = tag->store;
        trap->tag = igata_tag_key(tag);
        wasm_val_vec_copy(&trap->payload, args);
        if (trap->payload.size != args->size) { wasm_trap_delete(trap); return igata_trap(10); }
    }
    return trap;
}
static inline wasm_trap_t *igata_throw(const wasm_tag_t *tag) {
    wasm_val_vec_t empty = WASM_EMPTY_VEC;
    return igata_throw_values(tag, &empty);
}
static inline bool igata_exception_matches(const wasm_trap_t *trap, const wasm_tag_t *tag) {
    if (!trap || (trap->code != 22 && trap->code != 24) || wasm_extern_kind(tag) != WASM_EXTERN_TAG)
        return false;
    uint64_t key = trap->owner ? trap->owner + 1 + trap->tag : trap->tag;
    return key == igata_tag_key(tag);
}
static inline const wasm_val_vec_t *igata_exception_payload(const wasm_trap_t *trap) {
    return trap && (trap->code == 22 || trap->code == 24) ? &trap->payload : NULL;
}
static inline const igata_signature_t *igata_tag_signature(const igata_packet_t *p) {
    if (p->tag) {
        size_t index = 0;
        for (size_t i = 0; i < igata_import_count(); ++i) {
            if (igata_imports[i].kind == WASM_EXTERN_TAG && index++ == p->tag_index)
                return &igata_imports[i].signature;
        }
    } else {
        for (size_t i = 0; i < IGATA_EXPORT_COUNT; ++i) {
            if (igata_entities[i].kind == WASM_EXTERN_TAG && igata_entities[i].index == p->tag_index)
                return &igata_exports[i];
        }
    }
    return NULL;
}
static inline wasm_trap_t *igata_escaped(const wasm_func_t *f, const igata_packet_t *p) {
    const igata_signature_t *sig = igata_tag_signature(p);
    wasm_trap_t *trap = igata_trap(22);
    if (!trap->owned || !sig || sig->inputs != p->count) return trap;
    trap->owner = p->tag ? 0 : f->id;
    trap->tag = p->tag ? p->tag : p->tag_index;
    wasm_val_vec_new_uninitialized(&trap->payload, p->count);
    if (trap->payload.size != p->count) { wasm_trap_delete(trap); return igata_trap(10); }
    for (size_t i = 0; i < p->count; ++i) {
        wasm_val_t *v = &trap->payload.data[i];
        v->kind = (wasm_valkind_t)sig->params[i];
        if (!igata_unpack(f->store, f->id, p, i, v)) { wasm_trap_delete(trap); return igata_trap(10); }
    }
    return trap;
}
