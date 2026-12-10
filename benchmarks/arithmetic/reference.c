#include <stdint.h>
#include <stdio.h>

int main(void) {
    const int64_t n = 20000000;
    int64_t sum = 0;
    for (int64_t i = 1; i <= n; i++) {
        sum = (sum + i) % 1000000007;
    }
    if (sum != 8600000) {
        return 1;
    }
    puts("arithmetic ok");
    return 0;
}
