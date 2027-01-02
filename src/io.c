#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <errno.h>
#include <inttypes.h>

static void invalid_input(void) {
    fputs("fleon: expected a signed 64-bit decimal integer on stdin\n", stderr);
    exit(65);
}

static void discard_line(int c) {
    while (c != '\n' && c != EOF) c = getchar();
}

/* argv and its strings remain owned by the process for the lifetime of main. */
static int argument_count;
static char **arguments;
struct Allocation { struct Allocation *next; size_t size; };
static struct Allocation *allocations;
static uint64_t allocation_count, fail_after = UINT64_MAX;

void fleon_init_args(int argc, char **argv) {
    argument_count = argc > 0 ? argc - 1 : 0;
    arguments = argc > 0 ? argv + 1 : argv;
    const char *limit = getenv("FLEON_ALLOC_FAIL_AFTER");
    if (limit && *limit) {
        char *end;
        errno = 0;
        uintmax_t parsed = strtoumax(limit, &end, 10);
        if (!errno && !*end && parsed <= UINT64_MAX) fail_after = (uint64_t)parsed;
    }
}

void *fleon_alloc(size_t size) {
    if (allocation_count >= fail_after || size > SIZE_MAX - sizeof(struct Allocation)) return NULL;
    struct Allocation *allocation = malloc(sizeof(*allocation) + size);
    if (!allocation) return NULL;
    allocation->size = size;
    allocation->next = allocations;
    allocations = allocation;
    ++allocation_count;
    return allocation + 1;
}

void *fleon_realloc(void *pointer, size_t old_size, size_t new_size) {
    if (!pointer) return fleon_alloc(new_size);
    if (allocation_count >= fail_after || new_size > SIZE_MAX - sizeof(struct Allocation)) return NULL;
    struct Allocation **link = &allocations;
    while (*link && (void *)(*link + 1) != pointer) link = &(*link)->next;
    if (!*link || (*link)->size != old_size) {
        fputs("fleon: invalid allocation resize\n", stderr);
        exit(70);
    }
    struct Allocation *previous = *link;
    struct Allocation *resized = realloc(previous, sizeof(*resized) + new_size);
    if (!resized) return NULL;
    resized->size = new_size;
    *link = resized;
    ++allocation_count;
    return resized + 1;
}

void fleon_free(void *pointer, size_t size) {
    if (!pointer) return;
    struct Allocation **link = &allocations;
    while (*link && (void *)(*link + 1) != pointer) link = &(*link)->next;
    if (!*link || (*link)->size != size) {
        fputs("fleon: invalid or duplicate allocation release\n", stderr);
        exit(70);
    }
    struct Allocation *allocation = *link;
    *link = allocation->next;
    free(allocation);
}

void fleon_assert_no_leaks(void) {
    if (allocations) {
        fputs("fleon: owned allocation leaked\n", stderr);
        exit(70);
    }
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

/* Recoverable input errors: 1 means EOF/I/O; 2 means invalid or out of range. */
void fleon_try_read_int(int64_t *value, int64_t *error) {
    int c = getchar();
    while (c == ' ' || c == '\t') c = getchar();
    if (c == EOF) {
        *value = 0;
        *error = 1;
        return;
    }
    int negative = c == '-';
    if (negative || c == '+') c = getchar();
    if (c < '0' || c > '9') {
        discard_line(c);
        *value = 0;
        *error = 2;
        return;
    }
    uint64_t n = 0, limit = (uint64_t)INT64_MAX + negative;
    do {
        unsigned digit = (unsigned)(c - '0');
        if (n > (limit - digit) / 10) {
            discard_line(c);
            *value = 0;
            *error = 2;
            return;
        }
        n = n * 10 + digit;
        c = getchar();
    } while (c >= '0' && c <= '9');
    while (c == ' ' || c == '\t' || c == '\r') c = getchar();
    if ((c != '\n' && c != EOF) || ferror(stdin)) {
        discard_line(c);
        *value = 0;
        *error = 2;
        return;
    }
    *value = negative && n == limit ? INT64_MIN : negative ? -(int64_t)n : (int64_t)n;
    *error = 0;
}

/* One integer per line. Preserve the original fail-fast API. */
int64_t fleon_read_int(void) {
    int64_t value, error;
    fleon_try_read_int(&value, &error);
    if (error) invalid_input();
    return value;
}
