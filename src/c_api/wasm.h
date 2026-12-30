/* Compatibility aliases for source that includes the standard C header.
 * Keep the short macros out of igata.h and the C++ wrappers. */
#ifndef IGATA_WASM_H
#define IGATA_WASM_H
#include "igata.h"
#ifndef own
#define own
#endif
#ifndef WASM_API_EXTERN
#define WASM_API_EXTERN
#endif
#define wasm_name wasm_byte_vec
typedef float float32_t;
typedef double float64_t;
static const size_t MEMORY_PAGE_SIZE = 65536;
#endif
