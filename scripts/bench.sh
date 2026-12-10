#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

cargo build --release

z200c="target/release/z200c"

run_case() {
    local name="$1"
    shift
    local start
    local end
    start=$(date +%s%N)
    "$@" >/dev/null
    end=$(date +%s%N)
    awk -v name="$name" -v ns="$((end - start))" 'BEGIN { printf "%-32s %8.3f s\n", name, ns / 1000000000 }'
}

echo "z200c benchmark baseline"
echo "arch: $(uname -m)"
echo

for opt in -O0 -O2; do
    Z200C_LLVM_OPT="$opt" run_case "compile_pipeline_llvm_${opt}" \
        "$z200c" compile --backend=llvm examples/pipeline
    Z200C_VIRTUAL_TIME=1 run_case "run_pipeline_llvm_${opt}" \
        ./examples/pipeline/target/z200c/pipeline-llvm
done

if [ -d ../chill-test/corrected ]; then
    (
        cd ../chill-test
        Z200C_LLVM_OPT=-O2 run_case "compile_examples_llvm" \
            "../z200-chill/$z200c" compile --llvm corrected/all-examples-both-finite.ch
        Z200C_VIRTUAL_TIME=1 Z200C_MAX_PROCESS_STEPS=200000 run_case "run_examples_llvm" \
            corrected/target/z200c/all-examples-both-finite-llvm
    )
fi
