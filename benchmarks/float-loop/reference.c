#include <stdio.h>
#include <stdlib.h>

int main(void) {
    char line[64];
    if (fgets(line, sizeof(line), stdin) == NULL) {
        return 1;
    }
    int n = (int)strtol(line, NULL, 10);
    double x = 1.0;
    int checksum = 0;
    for (int i = 1; i <= n; i++) {
        x = x * 1.000001 + 0.5;
        if (x > 1000000.0) {
            x = x / 2.0;
            checksum++;
        }
    }
    printf("%d\n", checksum);
    return 0;
}
