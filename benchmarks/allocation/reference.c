#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(void) {
    char line[64];
    if (fgets(line, sizeof(line), stdin) == NULL) {
        return 1;
    }
    int n = (int)strtol(line, NULL, 10);
    int value = 0;
    for (int i = 1; i <= n; i++) {
        char *p = (char *)malloc(16);
        if (p == NULL) {
            return 1;
        }
        strcpy(p, "abc");
        if (strcmp(p, "abc") != 0) {
            free(p);
            return 1;
        }
        value++;
        free(p);
    }
    if (value != n) {
        return 1;
    }
    puts("allocation ok");
    return 0;
}
