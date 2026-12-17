/* Build (MSVC):  cl find.c /I..\include ferriseye_c.dll.lib
 * Build (gcc):   gcc find.c -I../include -L. -lferriseye_c -o find
 * Run:           find button.png screenshot.png
 */
#include <stdio.h>
#include "ferriseye.h"

int main(int argc, char **argv) {
    if (argc < 3) {
        fprintf(stderr, "usage: %s <template> <image>\n", argv[0]);
        return 2;
    }
    FeTemplate *tpl = fe_template_open(argv[1]);
    if (!tpl) {
        fprintf(stderr, "error: %s\n", fe_last_error());
        return 1;
    }
    FeMatch m;
    int32_t r = fe_find_in_file(tpl, argv[2], 0.9f, 0, &m);
    if (r == 1)
        printf("found at x=%d y=%d (%ux%u) score=%.4f\n", m.x, m.y, m.width, m.height, m.score);
    else if (r == 0)
        printf("not found\n");
    else
        fprintf(stderr, "error: %s\n", fe_last_error());
    fe_template_free(tpl);
    return r < 0;
}
