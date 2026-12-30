// SPDX-License-Identifier: MIT
#include "png.h"
#include <string.h>

static unsigned char input[256], pixels[5][8 * 4];

unsigned char *png_input(void) { return input; }

struct cursor {
    size_t offset, size;
};

static void read_bytes(png_structp png, png_bytep dst, size_t count) {
    struct cursor *src = png_get_io_ptr(png);
    if (count > src->size - src->offset) png_error(png, "truncated image");
    memcpy(dst, input + src->offset, count);
    src->offset += count;
}

// Only accept the fixture's dimensions and encoding. Without setjmp a
// fatal decoder error traps the guest, so invoke it only on known inputs.
unsigned char *png_decode(unsigned size) {
    if (size < 8 || size > sizeof input || png_sig_cmp(input, 0, 8)) return NULL;
    png_structp png = png_create_read_struct(PNG_LIBPNG_VER_STRING, NULL, NULL, NULL);
    if (!png) return NULL;
    png_infop info = png_create_info_struct(png);
    struct cursor src = {0, size};
    unsigned char *result = NULL;
    if (!info) goto done;
    png_set_read_fn(png, &src, read_bytes);
    png_read_info(png, info);
    if (png_get_image_width(png, info) != 8 || png_get_image_height(png, info) != 5 ||
        png_get_color_type(png, info) != PNG_COLOR_TYPE_PALETTE ||
        png_get_bit_depth(png, info) != 8 ||
        png_get_interlace_type(png, info) != PNG_INTERLACE_NONE ||
        !png_get_valid(png, info, PNG_INFO_tRNS)) goto done;
    png_set_palette_to_rgb(png);
    png_set_tRNS_to_alpha(png);
    png_read_update_info(png, info);
    if (png_get_rowbytes(png, info) != sizeof pixels[0]) goto done;
    for (unsigned row = 0; row < 5; row++) png_read_row(png, pixels[row], NULL);
    png_read_end(png, info);
    if (src.offset == size) result = pixels[0];
done:
    png_destroy_read_struct(&png, &info, NULL);
    return result;
}
