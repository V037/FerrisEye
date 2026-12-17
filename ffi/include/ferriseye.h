/*
 * FerrisEye C API: fast template matching.
 * Link against ferriseye_c.dll (Windows, import lib ferriseye_c.dll.lib) or libferriseye_c.so / .dylib.
 *
 * All strings are UTF-8. Functions returning int32_t use:
 *    1  = found (result written to *out if out != NULL)
 *    0  = not found
 *   -1  = error, call fe_last_error() for a message (valid until the next call on this thread)
 * `threads` = 0 uses every CPU core. `confidence` is the minimum score, 0.9 is a good default.
 */
#ifndef FERRISEYE_H
#define FERRISEYE_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct FeTemplate FeTemplate;
typedef struct FeScreen FeScreen;

typedef struct FeMatch {
    int32_t x;        /* top-left corner */
    int32_t y;
    uint32_t width;
    uint32_t height;
    float score;      /* 1.0 = pixel-perfect */
} FeMatch;

const char *fe_version(void);
const char *fe_last_error(void);

/* Templates: build once, search many times. Free with fe_template_free. NULL on error. */
FeTemplate *fe_template_open(const char *path_utf8);
FeTemplate *fe_template_from_gray(const uint8_t *data, uint32_t width, uint32_t height);
FeTemplate *fe_template_from_rgba(const uint8_t *data, uint32_t width, uint32_t height);
void fe_template_free(FeTemplate *tpl);
uint32_t fe_template_width(const FeTemplate *tpl);
uint32_t fe_template_height(const FeTemplate *tpl);

/* Search an 8-bit grayscale buffer of width*height bytes. */
int32_t fe_find_in_gray(const FeTemplate *tpl, const uint8_t *data, uint32_t width,
                        uint32_t height, float confidence, uint32_t threads, FeMatch *out);

/* Search an image file (PNG, JPEG, BMP). */
int32_t fe_find_in_file(const FeTemplate *tpl, const char *image_path_utf8, float confidence,
                        uint32_t threads, FeMatch *out);

#ifdef _WIN32
/* Screen capture session (Windows only). Reuse it: setup is slow, captures are fast.
 * Match coordinates are desktop pixels, ready for SetCursorPos / SendInput. */
FeScreen *fe_screen_new(void);
void fe_screen_free(FeScreen *screen);
int32_t fe_screen_find(FeScreen *screen, const FeTemplate *tpl, float confidence,
                       uint32_t threads, FeMatch *out);
#endif

#ifdef __cplusplus
}
#endif

#endif /* FERRISEYE_H */
