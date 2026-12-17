#!/usr/bin/env bash
# Install duxit from npm tarballs, as a user would, and run it: the launcher,
# the binary package for this machine, and a JS rule from a plugin.
# Usage: scripts/npm-smoke.sh <path to a release duxit binary>
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
bin="$1"
key="$(node -p 'process.platform + "-" + process.arch')"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

node "$repo/npm/check.js"
cp -R "$repo/npm" "$work/npm"
cp "$bin" "$work/npm/cli-$key/duxit"
chmod 755 "$work/npm/cli-$key/duxit"
(cd "$work/npm/cli-$key" && npm pack --silent --pack-destination "$work") >/dev/null
(cd "$work/npm/duxit" && npm pack --silent --pack-destination "$work") >/dev/null

# The corpus is the project; its plugin is installed like a real one.
cp -R "$repo/tests/corpus" "$work/project"
mv "$work/project/node_modules/@opticaal/duxit-rules" "$work/plugin"
rm -rf "$work/project/node_modules"
cd "$work/project"
npm init -y >/dev/null
# The launcher's binary packages are not on the registry here: install the
# one for this machine from its tarball, and skip the optional rest.
npm install --no-audit --no-fund --omit=optional \
  "$work"/duxit-cli-"$key"-*.tgz "$work"/duxit-[0-9]*.tgz "$work/plugin" >/dev/null
test -f node_modules/@opticaal/duxit-rules/package.json
test -x node_modules/.bin/duxit

npx --no-install duxit --version
npx --no-install duxit test-rules | tail -1
# The corpus has blocking problems on purpose: exit 1, with the JS rule's.
set +e
out="$(npx --no-install duxit check --cap 0 --format json)"
code=$?
set -e
test "$code" = 1
echo "$out" | node -e '
  const v = JSON.parse(require("fs").readFileSync(0, "utf8"));
  const n = v.problems.filter((p) => p.rule === "opticaal/clickable-needs-keyboard").length;
  if (n !== 2) { console.error(`expected 2 JS rule problems, got ${n}`); process.exit(1); }
  console.log(`npm install works on ${process.platform}-${process.arch}: ${v.summary.problems} problems, ${n} from the JS rule`);
'
