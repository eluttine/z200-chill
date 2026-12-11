#include <stdio.h>
#include <stdlib.h>

#define SLOTS 1024

typedef struct {
    int value;
    long long weight;
} Cell;

static Cell cells[SLOTS];

int main(void) {
    char line[64];
    if (fgets(line, sizeof(line), stdin) == NULL) {
        return 1;
    }
    int n = (int)strtol(line, NULL, 10);
    if (n < 0) {
        return 1;
    }
    for (int i = 1; i <= n; i++) {
        int slot = i % SLOTS;
        cells[slot].value = i;
        cells[slot].weight = (long long)i * 3;
    }
    long long sum = 0;
    for (int i = 0; i < SLOTS; i++) {
        sum += (long long)cells[i].value + cells[i].weight;
    }
    printf("%lld\n", sum);
    return 0;
}
