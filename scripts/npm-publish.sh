#!/usr/bin/env bash
# Publish the npm packages to the registry npm is set up for: the binary
# packages first (`duxit` depends on them), then `duxit`. A version that is
# already published is skipped, so a release that failed halfway can run again.
# Usage: scripts/npm-publish.sh <folder with duxit-<platform>/duxit binaries>
set -euo pipefail
art="$(cd "$1" && pwd)"
cd "$(dirname "$0")/.."

package_id() {
  node -p "const p = require('./$1/package.json'); p.name + '@' + p.version"
}

publish() {
  local dir="$1" id
  id="$(package_id "$dir")"
  if npm view "$id" version >/dev/null 2>&1; then
    echo "$id is already published: skipped"
    return
  fi
  # A release candidate must not become what `npm i @duxit/cli` installs.
  local tag=latest
  case "$id" in @*@*-*) tag=next ;; esac
  # Relative paths: `npm publish npm/duxit` would read a GitHub shorthand.
  npm publish "./$dir" --access public --tag "$tag"
}

for dir in npm/cli-*; do
  key="${dir#npm/cli-}"
  exe=duxit
  case "$key" in win32-*) exe=duxit.exe ;; esac
  cp "$art/duxit-$key/$exe" "$dir/$exe"
  chmod 755 "$dir/$exe"
  publish "$dir"
done

# npm can accept a publish before users can download it. An early npx
# install can then cache the launcher without its optional dependency.
registry="$(npm config get registry)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
verify_binary() (
  cd "$work" || exit 1
  # Use an empty user config and a cold cache, separate from the publisher.
  local metadata
  metadata="$(npm pack "$1" --registry "$registry" --userconfig ./empty.npmrc --cache ./cache \
    --ignore-scripts --prefer-online --fetch-retries=0 --fetch-timeout=15000 --json)" || exit 1
  node -e '
      const parsed = JSON.parse(require("node:fs").readFileSync(0, "utf8"));
      const [pkg] = Array.isArray(parsed) ? parsed : Object.values(parsed);
      const [id, exe] = process.argv.slice(1);
      if (!pkg || pkg.id !== id || !pkg.files.some(f => f.path === exe && f.size > 0)) {
        console.error("Expected " + exe + " in " + id);
        process.exit(1);
      }
    ' "$1" "$2" <<< "$metadata"
)

# Registry metadata can lag publication by several minutes. Check quickly
# at first, then once a minute. Ten minutes of waits per package at most.
delays=(10 20 30 60 60 60 60 60 60 60 60 60)
attempts=$((${#delays[@]} + 1))
for dir in npm/cli-*; do
  id="$(package_id "$dir")"
  exe=duxit
  case "$dir" in npm/cli-win32-*) exe=duxit.exe ;; esac
  for ((attempt=1; attempt<=attempts; attempt++)); do
    if verify_binary "$id" "$exe"; then
      echo "Verified $id"
      break
    fi
    if (( attempt == attempts )); then
      echo "Cannot download and verify $id. Refusing to publish @duxit/cli." >&2
      exit 1
    fi
    delay=${delays[attempt-1]}
    echo "Waiting for $id (attempt $attempt/$attempts). Retrying in ${delay}s." >&2
    sleep "$delay"
  done
done
publish npm/duxit
