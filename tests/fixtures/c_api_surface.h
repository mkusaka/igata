/* Check public spellings against WebAssembly/wasm-c-api 9d6b9376.
 * Addresses force C and C++ to resolve every name without invoking it. */
#include <wasm.h>

#define API(name) (void)&wasm_##name
#define LIFETIME(name) API(name##_copy); API(name##_delete)
#define VECTOR(name) \
    LIFETIME(name##_vec); API(name##_vec_new_empty); \
    API(name##_vec_new_uninitialized); API(name##_vec_new)
#define TYPE(name) LIFETIME(name); VECTOR(name)
#define CAST(a, b) \
    API(a##_as_##b); API(a##_as_##b##_const); API(b##_as_##a); API(b##_as_##a##_const)
#define EXTTYPE(name) TYPE(name); CAST(name, externtype)
#define HANDLE(name) \
    LIFETIME(name); API(name##_same); API(name##_get_host_info); \
    API(name##_set_host_info); API(name##_set_host_info_with_finalizer)
#define REF(name) HANDLE(name); CAST(name, ref)
#define EXTERNAL(name) REF(name); CAST(name, extern)

static inline void check_c_api(void) {
    own wasm_name_t name;
    wasm_name_new_empty(&name);
    wasm_name_delete(&name);
    (void)sizeof(float32_t);
    (void)sizeof(float64_t);
    (void)MEMORY_PAGE_SIZE;
    VECTOR(byte);
    API(name_new_empty); API(name_copy); API(name_delete); API(name_new_uninitialized);
    API(engine_delete); API(config_delete); API(store_delete);
    TYPE(valtype); TYPE(externtype); TYPE(importtype); TYPE(exporttype);
    EXTTYPE(functype); EXTTYPE(globaltype); EXTTYPE(memorytype);
    EXTTYPE(tabletype); EXTTYPE(tagtype);
    VECTOR(val); VECTOR(frame); VECTOR(extern);
    API(frame_delete); API(module_share); API(module_obtain); API(shared_module_delete);
    HANDLE(ref); REF(trap); REF(foreign); REF(module); REF(instance); REF(extern);
    EXTERNAL(func); EXTERNAL(memory); EXTERNAL(table); EXTERNAL(global);
    API(config_new); API(engine_new); API(engine_new_with_config); API(exporttype_name);
    API(exporttype_new); API(exporttype_type); API(extern_kind); API(extern_type);
    API(externtype_kind); API(foreign_new); API(frame_copy); API(frame_func_index);
    API(frame_func_offset); API(frame_instance); API(frame_module_offset); API(func_call);
    API(func_new); API(func_new_with_env); API(func_param_arity); API(func_result_arity);
    API(func_type); API(functype_new); API(functype_new_0_0); API(functype_new_0_1);
    API(functype_new_0_2); API(functype_new_1_0); API(functype_new_1_1); API(functype_new_1_2);
    API(functype_new_2_0); API(functype_new_2_1); API(functype_new_2_2); API(functype_new_3_0);
    API(functype_new_3_1); API(functype_new_3_2); API(functype_params); API(functype_results);
    API(global_get); API(global_new); API(global_set); API(global_type); API(globaltype_content);
    API(globaltype_mutability); API(globaltype_new); API(importtype_module); API(importtype_name);
    API(importtype_new); API(importtype_type); API(instance_exports); API(instance_new);
    API(memory_data); API(memory_data_size); API(memory_grow); API(memory_new); API(memory_size);
    API(memory_type); API(memorytype_limits); API(memorytype_new); API(module_deserialize);
    API(module_exports); API(module_imports); API(module_new); API(module_serialize);
    API(module_validate); API(name_new); API(name_new_from_string); API(name_new_from_string_nt);
    API(store_new); API(table_get); API(table_grow); API(table_new); API(table_set);
    API(table_size); API(table_type); API(tabletype_element); API(tabletype_limits);
    API(tabletype_new); API(tagtype_functype); API(tagtype_new); API(trap_message); API(trap_new);
    API(trap_origin); API(trap_trace); API(val_copy); API(val_delete); API(val_init_ptr);
    API(val_ptr); API(valkind_is_num); API(valkind_is_ref); API(valtype_is_num);
    API(valtype_is_ref); API(valtype_kind); API(valtype_new); API(valtype_new_externref);
    API(valtype_new_f32); API(valtype_new_f64); API(valtype_new_funcref); API(valtype_new_i32);
    API(valtype_new_i64);
}
#undef EXTERNAL
#undef REF
#undef HANDLE
#undef EXTTYPE
#undef CAST
#undef TYPE
#undef VECTOR
#undef LIFETIME
#undef API
