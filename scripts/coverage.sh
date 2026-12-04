#!/usr/bin/env bash
# Coverage gate: every line, region, function and branch of the production code must be covered.
#
# Usage: scripts/coverage.sh [extra cargo llvm-cov report arguments, for example --html]
#
# Requires cargo-llvm-cov and the llvm-tools component (rustup component add llvm-tools); branch coverage needs the
# pinned nightly toolchain. The measured tests are the deterministic ones: unit tests, the CLI tests and the README
# examples. The proptest properties in tests/robustness.rs draw random inputs, so code reached only by them would make
# the result vary between runs. src/test_fixtures.rs is test support code and is not measured.
set -euo pipefail

cd "$(dirname "$0")/.."

ignore='src/test_fixtures\.rs$'
summary=target/llvm-cov/summary.json

cargo llvm-cov clean --workspace
cargo llvm-cov --no-report --locked --branch --lib --bins --test cli --test readme
cargo llvm-cov report --branch --ignore-filename-regex "$ignore" --show-missing-lines "$@"
mkdir -p "$(dirname "$summary")"
cargo llvm-cov report --branch --ignore-filename-regex "$ignore" --json --summary-only --output-path "$summary"

if jq -e '.data[0].totals | [.lines, .regions, .functions, .branches] | all(.covered == .count)' "$summary" > /dev/null
then
    echo "Coverage gate passed: 100% of lines, regions, functions and branches"
else
    jq -r '.data[0].totals | {lines, regions, functions, branches} | to_entries[] | select(.value.covered != .value.count)
        | "\(.key): \(.value.count - .value.covered) of \(.value.count) not covered"' "$summary"
    echo "Coverage gate failed: list the uncovered regions and branches with scripts/coverage.sh --text" >&2
    exit 1
fi
