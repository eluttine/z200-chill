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
    int n = (int)strtol(line, NULL, 10);
    if (n < 0 || n > MAX_N) {
        return 1;
    }
    for (int i = 1; i <= n; i++) {
        values[i - 1] = (int64_t)i * 2;
    }
    int64_t sum = 0;
    for (int i = 1; i <= n; i++) {
        int64_t target = (int64_t)i * 2 + (i % 2);
        int low = 1;
        int high = n;
        int found = 0;
        while (low <= high) {
            int mid = (low + high) / 2;
            if (values[mid - 1] == target) {
                found = mid;
                break;
            } else if (values[mid - 1] < target) {
                low = mid + 1;
            } else {
                high = mid - 1;
            }
        }
        sum += found;
    }
    printf("%lld\n", (long long)sum);
    return 0;
}
