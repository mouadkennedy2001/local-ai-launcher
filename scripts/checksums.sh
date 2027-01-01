#!/usr/bin/env bash
# Generates SHA256SUMS.txt for all release artifacts in a directory.
set -euo pipefail
DIST_DIR="${1:-$(cd "$(dirname "$0")/.." && pwd)/dist}"
if [[ ! -d "$DIST_DIR" ]]; then
  echo "Distribution directory not found: $DIST_DIR" >&2
  exit 1
fi
cd "$DIST_DIR"
find . -maxdepth 1 -type f ! -name 'SHA256SUMS.txt' -printf '%f\n' | sort | while read -r file; do
  sha256sum "$file"
done > SHA256SUMS.txt
cat SHA256SUMS.txt
echo "Wrote $DIST_DIR/SHA256SUMS.txt"
