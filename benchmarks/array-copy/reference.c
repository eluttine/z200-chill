#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#define SLOTS 500000

static int64_t source[SLOTS];
static int64_t target[SLOTS];

int main(void) {
    char line[64];
    if (fgets(line, sizeof(line), stdin) == NULL) {
        return 1;
    }
    int n = (int)strtol(line, NULL, 10);
    if (n < 0 || n > SLOTS) {
        return 1;
    }
    for (int i = 0; i < n; i++) {
        source[i] = (int64_t)(i + 1) * 3;
    }
    for (int i = 0; i < n; i++) {
        target[i] = source[i];
    }
    for (int i = 0; i < n; i++) {
        source[i] = 0;
    }
    int64_t sum = 0;
    for (int i = 0; i < n; i++) {
        sum += target[i];
    }
    printf("%lld\n", (long long)sum);
    return 0;
}
