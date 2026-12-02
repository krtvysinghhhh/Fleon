#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <errno.h>
#include <inttypes.h>

static void invalid_input(void) {
    fputs("fleon: expected a signed 64-bit decimal integer on stdin\n", stderr);
    exit(65);
}

/* argv and its strings remain owned by the process for the lifetime of main. */
static int argument_count;
static char **arguments;

void fleon_init_args(int argc, char **argv) {
    argument_count = argc > 0 ? argc - 1 : 0;
    arguments = argc > 0 ? argv + 1 : argv;
}

int64_t fleon_argc(void) {
    return argument_count;
}

int64_t fleon_arg_int(int64_t index) {
    if (index >= 0 && index < argument_count) {
        const char *start = arguments[index];
        const char *digits = start + (*start == '+' || *start == '-');
        char *end;
        errno = 0;
        intmax_t n = strtoimax(start, &end, 10);
        if (*digits >= '0' && *digits <= '9' && !*end && !errno &&
            n >= INT64_MIN && n <= INT64_MAX) return (int64_t)n;
    }
    fputs("fleon: expected a signed decimal integer argument at the specified index\n", stderr);
    exit(65);
}

/* One integer per line. Accumulate an unsigned magnitude so INT64_MIN fits. */
int64_t fleon_read_int(void) {
    int c = getchar();
    while (c == ' ' || c == '\t') c = getchar();
    int negative = c == '-';
    if (negative || c == '+') c = getchar();
    if (c < '0' || c > '9') invalid_input();
    uint64_t n = 0, limit = (uint64_t)INT64_MAX + negative;
    do {
        unsigned digit = (unsigned)(c - '0');
        if (n > (limit - digit) / 10) invalid_input();
        n = n * 10 + digit;
        c = getchar();
    } while (c >= '0' && c <= '9');
    while (c == ' ' || c == '\t' || c == '\r') c = getchar();
    if ((c != '\n' && c != EOF) || ferror(stdin)) invalid_input();
    if (negative && n == limit) return INT64_MIN;
    return negative ? -(int64_t)n : (int64_t)n;
}
