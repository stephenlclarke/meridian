#!/bin/bash
# Only a measured, non-empty docs-only diff can bypass code checks.
set -euo pipefail

docs_only=false
if [[ "${BASE:-}" =~ ^[0-9a-f]{40}$ && "$BASE" != 0000000000000000000000000000000000000000 ]]; then
  paths=$(mktemp)
  trap 'rm "$paths"' EXIT
  if ! git cat-file -e "$BASE^{commit}" 2>/dev/null; then
    git fetch --no-tags --depth=1 origin "$BASE" || true
  fi
  if git diff --no-renames --name-only -z "$BASE" HEAD -- > "$paths"; then
    while IFS= read -r -d '' path; do
      case "$path" in
        docs/meridian/*) docs_only=true ;;
        *) docs_only=false; break ;;
      esac
    done < "$paths"
  fi
fi
printf 'docs_only=%s\n' "$docs_only" >> "$GITHUB_OUTPUT"
