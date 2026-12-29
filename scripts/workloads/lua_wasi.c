// The command has neither a process launcher nor writable temporary files.
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>

FILE *tmpfile(void) {
    errno = ENOSYS;
    return NULL;
}
int system(const char *cmd) {
    if (!cmd) return 0;
    errno = ENOSYS;
    return -1;
}

// WASI libc accepts locale names for which it has no decimal separator
// data. Advertise only the C locale actually implemented by this host.
#include <locale.h>
#include <string.h>
char *igata_setlocale(int category, const char *name) {
    (void)category;
    if (name && *name && strcmp(name, "C") && strcmp(name, "POSIX")) return NULL;
    return "C";
}
