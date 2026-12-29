#!/usr/bin/env bash
# Fails unless VERSION can be released now, so that every app that is offered an update can
# also install it. Apps go by the version, but Android goes by the build number, which is
# the number of the workflow run. Both have to grow together:
# - the version is higher than every one released before, beta versions included;
# - nothing was released since this run was created. A run that is started again keeps its
#   old build number.
#
# Usage: check-release-order.sh VERSION RUN_CREATED_AT < releases
# with one release a line: TAG PUBLISHED_AT (times like 2026-01-31T12:00:00Z).
set -euo pipefail
version="${1:?version}" created="${2:?time the run was created}"

# "~" sorts before everything, as a pre-release sorts before its release.
key() { printf '%s\n' "${1#v}" | tr '-' '~'; }
fail() { echo "::error::$1"; exit 1; }

mine="$(key "$version")"
while read -r tag published; do
  [[ "$tag" =~ ^v?[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]] || continue
  theirs="$(key "$tag")"
  if [ "$mine" = "$theirs" ] || [ "$(printf '%s\n%s\n' "$mine" "$theirs" | LC_ALL=C sort -V | tail -1)" != "$mine" ]; then
    fail "$version isn't higher than $tag, which is already released. Choose a higher version."
  fi
  if [[ "$published" > "$created" ]]; then
    fail "$tag was released after this run was created. Start a new run instead of this one."
  fi
done
echo "$version can be released."
