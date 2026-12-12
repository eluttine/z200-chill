#include <setjmp.h>
#include <stdio.h>
#include <stdlib.h>

static jmp_buf raised;

int main(void) {
    char line[64];
    if (fgets(line, sizeof(line), stdin) == NULL) {
        return 1;
    }
    int n = (int)strtol(line, NULL, 10);
    long long caught = 0;
    for (int i = 0; i < n; i++) {
        if (setjmp(raised) == 0) {
            longjmp(raised, 1);
            caught += 1000000;
        } else {
            caught += 1;
        }
    }
    printf("%lld\n", caught);
    return 0;
}
