#!/bin/sh
# Line coverage of the tests that open no window, which fails under 85 %.
# Needs: brew install cargo-llvm-cov && rustup component add llvm-tools-preview
set -eu
cd "$(dirname "$0")/.."

cargo llvm-cov clean --workspace
cargo llvm-cov --no-report --workspace --lib --bins
cargo llvm-cov --no-report -p vt --tests
# A subprocess that is killed leaves a profile it never finished: that one alone is left out.
cargo llvm-cov report --summary-only --failure-mode all --fail-under-lines 85 "$@"
