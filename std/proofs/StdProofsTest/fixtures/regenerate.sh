#!/usr/bin/env bash
# Rewrite the three contract documents the entry tests load, at this checkout's std.
#
#   bash StdProofsTest/fixtures/regenerate.sh [path/to/solcore]
#
# The compiler is the first argument, else $SOLCORE, else `solcore` on the PATH. Rerun it
# after any change to std's .sol files: each test pins its document's hash, and each
# document depends on std's hash.
set -euo pipefail

solcore="${1:-${SOLCORE:-solcore}}"
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../../../.." && pwd)"
std="$repo/std"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

emit() {
  local name="$1" source="$2"
  "$solcore" --emit-sail --std-root "$std" -o "$work/$name" "$source"
  cp "$work/$name/main.sail.json" "$here/$name.sail.json"
  echo "$name.sail.json $(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["hash"])' "$here/$name.sail.json")"
}

emit ownable "$repo/tests/e2e/ownable/main.sol"
# solcore-lean's Tests/Project/src/main.sol. Kept as .sol.txt: every .sol file under std/
# would join std's library and change its hash. Compiled as main.sol, the module `main`.
mkdir "$work/minierc20-src"
cp "$here/minierc20.sol.txt" "$work/minierc20-src/main.sol"
emit minierc20 "$work/minierc20-src/main.sol"
emit returning "$repo/crates/driver/tests/fixtures/sail/returning/main.sol"
