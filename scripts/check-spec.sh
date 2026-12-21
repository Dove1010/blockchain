#!/usr/bin/env bash
# Verifies the contract's exported entry points match the committed spec
# baseline and the documented API in CONTRACT_API.md (issue #750).
#
# Usage: scripts/check-spec.sh
set -euo pipefail
cd "$(dirname "$0")/.."

BASELINE="docs/contract-spec.baseline.json"
API_DOC="docs/CONTRACT_API.md"
LIB="contracts/ticketing/src/lib.rs"
poolEscalationRound?: number;
poolEscalatedAt?: string;
backupJurors?: string[];
needsManualReview?: boolean;

extracted="$(mktemp)"
generated="$(mktemp)"
trap 'rm -f "$extracted" "$generated"' EXIT

grep -oP 'pub fn \K[a-zA-Z0-9_]+' "$LIB" | LC_ALL=C sort -u > "$extracted"

awk 'BEGIN{printf "["} {printf "%s\n  \"%s\"", (NR>1?",":""), $0} END{printf "\n]\n"}' \
  "$extracted" > "$generated"

if ! diff -u "$BASELINE" "$generated"; then
  echo "Error: exported contract spec diverges from $BASELINE" >&2
  echo "Update $BASELINE and $API_DOC together when the public API changes." >&2
  exit 1
fi

status=0
while IFS= read -r fn; do
  if ! grep -qx "$fn" "$extracted"; then
    echo "Error: $API_DOC documents '$fn' but it is not exported by $LIB" >&2
    status=1
  fi
done < <(grep -oP '^\| `\K[a-zA-Z0-9_]+(?=\()' "$API_DOC" | LC_ALL=C sort -u)

if [ "$status" -ne 0 ]; then
  exit 1
fi

echo "Contract spec matches $BASELINE and $API_DOC"
