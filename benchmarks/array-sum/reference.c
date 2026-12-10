#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#define MAX_N 1000000

static int64_t values[MAX_N];

int main(void) {
    char line[64];
    if (fgets(line, sizeof(line), stdin) == NULL) {
        return 1;
    }
    int64_t n = strtoll(line, NULL, 10);
    if (n < 0 || n > MAX_N) {
        return 1;
    }
    int64_t sum = 0;
    for (int64_t i = 1; i <= n; i++) {
        values[i - 1] = i;
        sum += values[i - 1];
    }
    /* Read the array through a volatile view so the optimizer cannot elide the
       stores above and turn this into a pure arithmetic loop. */
    volatile int64_t *observed = values;
    int64_t checksum = 0;
    for (int64_t i = 0; i < n; i++) {
        checksum += observed[i];
    }
    if (checksum != sum) {
        return 1;
    }
    if (sum != n * (n + 1) / 2) {
        return 1;
    }
    puts("array-sum ok");
    return 0;
}
