#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#define MAX_N 256

static int64_t a[MAX_N][MAX_N];
static int64_t b[MAX_N][MAX_N];
static int64_t c[MAX_N][MAX_N];

int main(void) {
    char line[64];
    if (fgets(line, sizeof(line), stdin) == NULL) {
        return 1;
    }
    int n = (int)strtol(line, NULL, 10);
    if (n < 0 || n > MAX_N) {
        return 1;
    }
    for (int i = 1; i <= n; i++) {
        for (int j = 1; j <= n; j++) {
            a[i - 1][j - 1] = i + j;
            b[i - 1][j - 1] = i - j;
        }
    }
    int64_t sum = 0;
    for (int i = 1; i <= n; i++) {
        for (int j = 1; j <= n; j++) {
            int64_t value = 0;
            for (int k = 1; k <= n; k++) {
                value += a[i - 1][k - 1] * b[k - 1][j - 1];
            }
            c[i - 1][j - 1] = value;
            sum += value;
        }
    }
    printf("%lld\n", (long long)sum);
    return 0;
}
