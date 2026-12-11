#include <stdio.h>
#include <stdlib.h>

static int fib(int x) {
    if (x < 2) {
        return x;
    }
    return fib(x - 1) + fib(x - 2);
}

int main(void) {
    char line[64];
    if (fgets(line, sizeof(line), stdin) == NULL) {
        return 1;
    }
    int n = (int)strtol(line, NULL, 10);
    printf("%d\n", fib(n));
    return 0;
}
