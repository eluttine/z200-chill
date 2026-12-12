#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#define MAX_SIZE 512

static int64_t matrix[MAX_SIZE][MAX_SIZE];
static int64_t transposed[MAX_SIZE][MAX_SIZE];

int main(void) {
    char line[64];
    if (fgets(line, sizeof(line), stdin) == NULL) {
        return 1;
    }
    int n = (int)strtol(line, NULL, 10);
    if (n < 0 || n > MAX_SIZE) {
        return 1;
    }
    for (int i = 1; i <= n; i++) {
        for (int j = 1; j <= n; j++) {
            matrix[i - 1][j - 1] = (int64_t)i * MAX_SIZE + j;
        }
    }
    for (int i = 1; i <= n; i++) {
        for (int j = 1; j <= n; j++) {
            transposed[j - 1][i - 1] = matrix[i - 1][j - 1];
        }
    }
    int64_t sum = 0;
    for (int i = 0; i < n; i++) {
        for (int j = 0; j < n; j++) {
            sum += transposed[i][j];
        }
    }
    printf("%lld\n", (long long)sum);
    return 0;
}
