#!/usr/bin/env bash
# Optional Linux native PGO experiment. Run the stages from the same clean
# source tree and retain the compiler logs for comparison with a normal build.
set -euo pipefail
case "$#" in
  2) ;;
  *) echo "Usage: bash bench/js/profile-build.sh instrument|train|optimize|check ABSOLUTE_DIRECTORY" >&2; exit 2 ;;
esac
work=$2
case "$work" in
  /*) ;;
  *) echo "Supply an absolute output directory" >&2; exit 2 ;;
esac
if [[ "$work" == / || "$work" =~ [[:space:]] ]]; then
  echo "Use a dedicated output path without whitespace" >&2
  exit 2
fi
toolchain=1.99.0
host=x86_64-unknown-linux-gnu
training="$(dirname "$0")/profile-catalog.js"
instrumented=$work/instrumented
optimized=$work/optimized
profile=$work/training.profdata
raw=$work/samples
train() {
  python3 -B - "$1" "$training" <<'PY'
from pathlib import Path
import json
import subprocess
import sys

binary, source = sys.argv[1:]
scene = Path(source).read_text(encoding="utf-8")
result = subprocess.run(
    [binary, "eval", "https://example.org/catalog",
     "--html", "<!doctype html><title>Catalog</title><body>",
     "--json", "--script", scene],
    check=True, capture_output=True, text=True, timeout=90,
)
row = json.loads(result.stdout)
expected = [173, 346, [[50088, 0, True], [160168, 31, True], [284928, 15, True]]]
if row["data"] != expected or row.get("notes"):
    raise ValueError("Training scene did not produce the expected totals and layout")
print(json.dumps(row["data"]))
PY
}
compile() {
  local stage=$1 flag=$2 dest=$3
  test ! -e "$dest"
  test -f Cargo.lock
  # Specify the host target so instrumented RUSTFLAGS apply to the target
  # crates and leave build scripts and procedural macros uninstrumented.
  unset CARGO_ENCODED_RUSTFLAGS
  export RUSTFLAGS="-C target-cpu=native -C $flag"
  export CARGO_TARGET_DIR="$work/target"
  cargo "+$toolchain" build --release --target "$host" --locked --offline \
    --jobs "${JOBS:-2}" -vv >"$work/$stage.log" 2>&1 || {
      tail -n 15 "$work/$stage.log" >&2
      return 1
    }
  local line
  line=$(grep -F 'rustc --crate-name crowser ' "$work/$stage.log" | tail -n 1)
  for option in opt-level=3 lto=fat codegen-units=1 panic=abort target-cpu=native "$flag"; do
    [[ $line == *"-C $option"* ]] || { echo "Missing $option" >&2; return 1; }
  done
  cp "$work/target/$host/release/crowser" "$dest"
  sha256sum "$dest" "$training"
  tail -n 1 "$work/$stage.log"
}
case "$1" in
  instrument)
    mkdir -p "$work"
    test ! -e "$profile"
    test ! -e "$raw"
    mkdir "$raw"
    compile instrument "profile-generate=$raw" "$instrumented"
    ;;
  train)
    test -x "$instrumented"
    test -d "$raw"
    test -z "$(ls -A "$raw")"
    export LLVM_PROFILE_FILE="$raw/catalog-%m.profraw"
    train "$instrumented"
    sha256sum "$raw"/catalog-*.profraw
    ;;
  optimize)
    test ! -e "$profile"
    sysroot=$(rustc "+$toolchain" --print sysroot)
    profdata=${LLVM_PROFDATA:-$sysroot/lib/rustlib/$host/bin/llvm-profdata}
    test -x "$profdata"
    LD_LIBRARY_PATH="$sysroot/lib:${LD_LIBRARY_PATH:-}" "$profdata" merge \
      -o "$profile" "$raw"/catalog-*.profraw
    sha256sum "$profile"
    compile optimize "profile-use=$profile" "$optimized"
    ;;
  check)
    train "$optimized"
    ;;
  *) echo "Expected instrument, train, optimize or check" >&2; exit 2 ;;
esac
