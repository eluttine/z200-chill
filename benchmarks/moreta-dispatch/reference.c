#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

struct Counter {
    int64_t value;
};

static void Counter_Add(struct Counter *counter, int64_t value) {
    counter->value += value;
}

static int64_t Counter_Get(const struct Counter *counter) {
    return counter->value;
}

int main(void) {
    char line[64];
    if (fgets(line, sizeof(line), stdin) == NULL) {
        return 1;
    }
    int n = (int)strtol(line, NULL, 10);
    struct Counter counter = {0};
    for (int i = 1; i <= n; i++) {
        Counter_Add(&counter, i);
    }
    printf("%lld\n", (long long)Counter_Get(&counter));
    return 0;
}
