typedef struct {
    wasm_instance_t *instance;
    uint32_t index;
    size_t offset, module_offset;
} wasm_frame_t;

static inline void wasm_frame_delete(wasm_frame_t *frame) {
    if (frame) { wasm_instance_delete(frame->instance); free(frame); }
}
static inline wasm_frame_t *wasm_frame_copy(const wasm_frame_t *frame) {
    if (!frame) return NULL;
    wasm_frame_t *copy = (wasm_frame_t *)malloc(sizeof *copy);
    if (copy) { *copy = *frame; wasm_instance_copy(copy->instance); }
    return copy;
}
static inline wasm_instance_t *wasm_frame_instance(const wasm_frame_t *frame) { return frame->instance; }
static inline uint32_t wasm_frame_func_index(const wasm_frame_t *frame) { return frame->index; }
static inline size_t wasm_frame_func_offset(const wasm_frame_t *frame) { return frame->offset; }
static inline size_t wasm_frame_module_offset(const wasm_frame_t *frame) { return frame->module_offset; }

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
IGATA_TYPE_VECTOR(frame)

/* Build the trace lazily. The Rust adapter only passes integer positions
 * and the caller's original context back to this C function. */
typedef struct { wasm_frame_vec_t frames; size_t capacity; } igata_trace_t;
static inline void igata_record_frame(uintptr_t out, uintptr_t context, uint32_t index,
        size_t offset, size_t module_offset) {
    igata_trace_t *trace = (igata_trace_t *)out;
    if (trace->frames.size == trace->capacity) {
        if (trace->capacity > SIZE_MAX / (2 * sizeof(wasm_frame_t *))) return;
        size_t cap = trace->capacity ? trace->capacity * 2 : 4;
        void *data = realloc(trace->frames.data, cap * sizeof(wasm_frame_t *));
        if (!data) return;
        trace->frames.data = (wasm_frame_t **)data;
        trace->capacity = cap;
    }
    wasm_frame_t frame = {(wasm_instance_t *)context, index, offset, module_offset};
    wasm_frame_t *copy = wasm_frame_copy(&frame);
    if (copy) trace->frames.data[trace->frames.size++] = copy;
}
