#!/usr/bin/env bash
# Publish the npm packages to the registry npm is set up for: the binary
# packages first (`duxit` depends on them), then `duxit`. A version that is
# already published is skipped, so a release that failed halfway can run again.
# Usage: scripts/npm-publish.sh <folder with duxit-<platform>/duxit binaries>
set -euo pipefail
art="$(cd "$1" && pwd)"
cd "$(dirname "$0")/.."

publish() {
  local dir="$1" id
  id="$(node -p "const p = require('./$dir/package.json'); p.name + '@' + p.version")"
  if npm view "$id" version >/dev/null 2>&1; then
    echo "$id is already published: skipped"
    return
  fi
  # Relative paths: `npm publish npm/duxit` would read a GitHub shorthand.
  npm publish "./$dir" --access public
}

for dir in npm/cli-*; do
  key="${dir#npm/cli-}"
  exe=duxit
  case "$key" in win32-*) exe=duxit.exe ;; esac
  cp "$art/duxit-$key/$exe" "$dir/$exe"
  chmod 755 "$dir/$exe"
  publish "$dir"
done
publish npm/duxit
