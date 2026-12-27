#!/usr/bin/env bash
# set-version.sh — stamp a release version across the whole project.
#
#   ./scripts/set-version.sh <smolvm-base> <build>
#   ./scripts/set-version.sh 1.45.13 2      # -> 1.45.13+2
#
# Version scheme: <smolvm version>+<build>, e.g. 1.45.13+1.
#   - the base tracks the smolvm release this build targets;
#   - the build number increments on EVERY release (1, 2, 3 …) so two
#     releases of the same smolvm base are always distinguishable.
# `+N` is semver build metadata — the only form Cargo/Tauri/npm accept
# (a fourth segment like 1.45.13.1 is not valid semver and cargo rejects it).
#
# Usage:
#   ./scripts/set-version.sh 1.45.14 1
#   git add -A && git commit -m "release: v1.45.14+1" && git tag v1.45.14+1

set -euo pipefail

[ $# -eq 2 ] || { sed -n '2,17p' "$0" | sed 's/^# \{0,1\}//'; exit 1; }
BASE="$1"
BUILD="$2"
[[ "$BASE" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "base must be X.Y.Z, got: $BASE" >&2; exit 1; }
[[ "$BUILD" =~ ^[0-9]+$ ]] || { echo "build must be a number, got: $BUILD" >&2; exit 1; }
V="${BASE}+${BUILD}"

cd "$(dirname "$0")/.."

# package.json
python3 - "$V" <<'PY'
import json, sys
v = sys.argv[1]
d = json.load(open('package.json'))
d['version'] = v
json.dump(d, open('package.json', 'w'), indent=2, ensure_ascii=False)
open('package.json', 'a').write('\n')
PY

# Cargo.toml — only the package's own line (deps keep their inline form)
sed -i "0,/^version = \"[^\"]*\"/s//version = \"$V\"/" src-tauri/Cargo.toml

# Cargo.lock — the line after name = "smolvm-desktop"
sed -i '/name = "smolvm-desktop"/{n;s/^version = .*/version = "'"$V"'"/;}' src-tauri/Cargo.lock

# tauri.conf.json
sed -i "s/^\(\s*\"version\": \)\"[^\"]*\"/\1\"$V\"/" src-tauri/tauri.conf.json

# installer default
sed -i "s/SMOLVM_DESKTOP_VERSION:-[^}]*/SMOLVM_DESKTOP_VERSION:-$V/" scripts/install-linux.sh

# README mentions
sed -i "s|Release <strong>[^<]*</strong>|Release <strong>$V</strong>|" README.md
sed -i "s|e\.g\. \`v[0-9.]*+*[0-9]*\`|e.g. \`v$V\`|" README.md
sed -i "s|its own base version ([^)]*)|its own base version ($V)|" README.md

echo "version stamped: $V"
grep -H "version" package.json src-tauri/tauri.conf.json | head -2
grep -H "^version" src-tauri/Cargo.toml
