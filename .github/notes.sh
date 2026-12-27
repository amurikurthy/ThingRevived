#!/bin/bash
# Prints the text of a release: notes.sh VERSION COMMIT SHA256SUMS
# What is new comes from docs/CHANGES.md if that has a part for this version, and else from the pull requests.
set -euo pipefail
V=$1 COMMIT=$2
new=$(awk -v v="## $V" '$0 == v {on = 1; next} /^## /{on = 0} on' docs/CHANGES.md)
if [ -z "${new//[[:space:]]/}" ]; then
  last=$(gh api "repos/$GH_REPO/releases" --jq '[.[] | select(.draft | not)][0].tag_name // empty')
  new=$(gh api "repos/$GH_REPO/releases/generate-notes" -f "tag_name=v$V" -f "target_commitish=$COMMIT" ${last:+-f "previous_tag_name=$last"} --jq .body)
fi
text() { sed -e "s/VERSION/$V/g" -e "s/COMMIT/$COMMIT/g" .github/release.md; }
text | sed '/^<!-- new -->$/,$d'
printf '%s\n' "$new"
text | sed '1,/^<!-- new -->$/d'
printf '\n## SHA-256\n\n```\n%s\n```\n' "$(cat "$3")"
