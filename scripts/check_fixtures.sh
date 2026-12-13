#!/usr/bin/env bash
# Compile and run the language fixtures with the LLVM backend.
#
# Usage:
#   scripts/check_fixtures.sh [--normal] [--debug] [--external] [--pipeline]
#
# With no mode arguments, all modes run. --debug recompiles run_ok fixtures with
# Z200C_LLVM_DEBUG=1, which also leaves those debug binaries in place.
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
Z200C="${Z200C:-$ROOT/target/debug/z200c}"
RUN_TIMEOUT="${RUN_TIMEOUT:-5}"
STEP_LIMIT="${STEP_LIMIT:-20000}"
failures=0
checks=0

if [[ ! -x "$Z200C" ]]; then
    echo "compiler not found: $Z200C (run cargo build)" >&2
    exit 2
fi

die_check() {
    local name="$1"
    local detail="$2"
    echo "$name: $detail"
    failures=$((failures + 1))
}

run_ok() {
    local debug="$1"
    local label="normal"
    [[ "$debug" == "1" ]] && label="debug"
    for file in "$ROOT"/tests/run_ok/*.ch; do
        local base
        base="$(basename "$file" .ch)"
        checks=$((checks + 1))
        if [[ "$debug" == "1" ]]; then
            Z200C_LLVM_DEBUG=1 "$Z200C" compile --llvm "$file" >/dev/null 2>&1
        else
            "$Z200C" compile --llvm "$file" >/dev/null 2>&1
        fi
        if [[ $? -ne 0 ]]; then
            die_check "$base" "$label compile failed"
            continue
        fi
        local output="$ROOT/tests/run_ok/target/z200c/$base-llvm"
        local stderr
        stderr="$(Z200C_VIRTUAL_TIME=1 Z200C_MAX_PROCESS_STEPS="$STEP_LIMIT" \
            timeout "$RUN_TIMEOUT" "$output" 2>&1 >/dev/null)"
        local status=$?
        if [[ $status -ne 0 ]]; then
            die_check "$base" "$label run failed ($status): $(tail -n 1 <<<"$stderr")"
        fi
    done
}

run_fail() {
    for file in "$ROOT"/tests/run_fail/*.ch; do
        local base expected output status
        base="$(basename "$file" .ch)"
        checks=$((checks + 1))
        expected="$(head -n 1 "${file%.ch}.error" 2>/dev/null || true)"
        output="$("$Z200C" compile --llvm "$file" 2>&1)"
        status=$?
        if [[ $status -eq 0 ]]; then
            local binary="$ROOT/tests/run_fail/target/z200c/$base-llvm"
            if [[ -x "$binary" ]]; then
                output="$(Z200C_VIRTUAL_TIME=1 Z200C_MAX_PROCESS_STEPS="$STEP_LIMIT" \
                    timeout "$RUN_TIMEOUT" "$binary" 2>&1)"
                status=$?
            fi
        fi
        if [[ $status -eq 0 ]]; then
            die_check "$base" "expected failure but succeeded"
        elif [[ -n "$expected" ]] && ! grep -qF -- "$expected" <<<"$output"; then
            die_check "$base" "diagnostic mismatch (expected: $expected)"
        fi
    done
}

external() {
    local corrected="$ROOT/../chill-test/corrected"
    [[ -d "$corrected" ]] || return 0
    for name in all-examples-both-finite-llvm all-examples-finite-llvm; do
        local binary="$corrected/target/z200c/$name"
        [[ -x "$binary" ]] || continue
        checks=$((checks + 1))
        Z200C_VIRTUAL_TIME=1 Z200C_MAX_PROCESS_STEPS=200000 \
            timeout 30 "$binary" >/dev/null 2>&1
        local status=$?
        if [[ $status -ne 0 ]]; then
            die_check "$name" "external run failed ($status)"
        fi
    done
}

pipeline() {
    checks=$((checks + 1))
    "$Z200C" compile --backend=llvm "$ROOT/examples/pipeline" >/dev/null 2>&1 ||
        { die_check "examples/pipeline" "compile failed"; return; }
    timeout 20 "$ROOT/examples/pipeline/target/z200c/pipeline-llvm" >/dev/null 2>&1
    local status=$?
    if [[ $status -ne 0 ]]; then
        die_check "examples/pipeline" "run failed ($status)"
    fi
}

modes=("$@")
if [[ ${#modes[@]} -eq 0 ]]; then
    modes=(--normal --debug --external --pipeline)
fi

for mode in "${modes[@]}"; do
    case "$mode" in
        --normal) run_ok 0; run_fail ;;
        --debug) run_ok 1 ;;
        --external) external ;;
        --pipeline) pipeline ;;
        *) echo "unknown mode: $mode" >&2; exit 2 ;;
    esac
done

if [[ $failures -ne 0 ]]; then
    echo "$failures of $checks checks failed"
    exit 1
fi
echo "$checks checks passed"
