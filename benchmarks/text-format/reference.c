#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int main(void) {
    char line[64];
    if (fgets(line, sizeof(line), stdin) == NULL) {
        return 1;
    }
    int n = (int)strtol(line, NULL, 10);
    char text[64];
    int64_t sum = 0;
    for (int i = 1; i <= n; i++) {
        snprintf(text, sizeof(text), "%d", i);
        int value = 0;
        sscanf(text, "%d", &value);
        sum += value;
    }
    printf("%lld\n", (long long)sum);
    return 0;
}
