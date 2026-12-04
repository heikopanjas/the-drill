#!/bin/bash
# Runs one fuzz target with the resource limits that turn slow inputs and large allocations into failures
#
# Usage: fuzz/run.sh <target> [seconds] [seed directory]
#   target: dissect_isobmff, dissect_any or dissect_id3v2
#   seconds: total fuzzing time (default 300)
#   seed directory: extra input files, read but not modified (such as real media files)
#
# The ISOBMFF dictionary lists every box type of src/isobmff/box.rs; regenerate it after adding box names with:
#   grep -oE 'b"([^"\\]|\\x[0-9A-Fa-f]{2}){4}"' src/isobmff/box.rs | sed -E 's/^b//' | LC_ALL=C sort -u > fuzz/isobmff.dict
set -euo pipefail

target="${1:?usage: fuzz/run.sh <target> [seconds] [seed directory]}"
seconds="${2:-300}"
cd "$(dirname "$0")"

corpora=("corpus/$target")
if [ -n "${3:-}" ]
then
    corpora+=("$3")
fi
# Expanded with ${dictionary[@]+...}: bash 3.2 (macOS) treats an empty array as unbound under set -u
dictionary=()
if [ "$target" != "dissect_id3v2" ]
then
    dictionary=("-dict=isobmff.dict")
fi

# -malloc_limit_mb below the default (the RSS limit) catches allocations sized by corrupt counts; -timeout catches
# inputs that make the dissector slow instead of failing
cargo fuzz run "$target" "${corpora[@]}" -- \
    -fork=4 -max_total_time="$seconds" -timeout=10 -rss_limit_mb=2048 -malloc_limit_mb=1024 -max_len=65536 ${dictionary[@]+"${dictionary[@]}"}
