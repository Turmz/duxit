#!/usr/bin/env bash
# Simulate delayed and broken downloads without contacting any registry.
set -euo pipefail
cd "$(dirname "$0")/.."
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir "$work/scripts" "$work/bin"
cp scripts/npm-publish.sh "$work/scripts/"
for dir in npm/cli-* npm/duxit; do
  mkdir -p "$work/$dir"
  cp "$dir/package.json" "$work/$dir/"
  if [[ "$dir" == npm/cli-* ]]; then
    dest="$work/artifacts/duxit-${dir#npm/cli-}"
    mkdir -p "$dest"
    touch "$dest/duxit" "$dest/duxit.exe"
  fi
done

export LOG="$work/log"
cat > "$work/bin/npm" <<'MOCK'
#!/usr/bin/env bash
set -eu
echo "$1 $2" >> "$LOG"
[[ "$1" != publish ]] || echo "$*" >> "$LOG.publish"
case "$1" in
  config) echo "https://registry.invalid/" ;;
  view)
    # A previous run already submitted every binary.
    [[ "$SCENARIO" == resume && "$2" == @duxit/cli-*@* ]] ;;
  publish) ;;
  pack)
    exe=duxit
    size=1
    case "$2" in
      @duxit/cli-win32-*) exe=duxit.exe ;;
      @duxit/cli-darwin-arm64@*)
        if [[ "$SCENARIO" == slow && $(grep -c "^pack $2$" "$LOG") -le 12 ]]; then
          echo "npm error code ETARGET" >&2
          exit 1
        elif [[ "$SCENARIO" == broken ]]; then
          exe=package.json
        elif [[ "$SCENARIO" == empty ]]; then
          size=0
        elif [[ "$SCENARIO" == delayed && "$(grep -c "^pack $2$" "$LOG")" == 1 ]]; then
          exit 1
        fi ;;
    esac
    if [[ "${PACK_FORMAT:-array}" == object ]]; then
      printf '{"%s":{"id":"%s","files":[{"path":"%s","size":%d}]}}\n' "${2%@*}" "$2" "$exe" "$size"
    else
      printf '[{"id":"%s","files":[{"path":"%s","size":%d}]}]\n' "$2" "$exe" "$size"
    fi ;;
  *) exit 1 ;;
esac
MOCK
printf '#!/usr/bin/env bash\necho "sleep $1" >> "$LOG"\n' > "$work/bin/sleep"
chmod +x "$work/bin/"*
export PATH="$work/bin:$PATH"

SCENARIO=delayed "$work/scripts/npm-publish.sh" "$work/artifacts"
test "$(grep -c '^pack @duxit/cli-darwin-arm64@' "$LOG")" = 2
test "$(grep '^pack ' "$LOG" | sort -u | wc -l)" -eq 6
test "$(tail -1 "$LOG")" = 'publish ./npm/duxit'

: > "$LOG"
PACK_FORMAT=object SCENARIO=delayed "$work/scripts/npm-publish.sh" "$work/artifacts"
test "$(grep -c '^pack @duxit/cli-darwin-arm64@' "$LOG")" = 2
test "$(grep '^pack ' "$LOG" | sort -u | wc -l)" -eq 6
test "$(tail -1 "$LOG")" = 'publish ./npm/duxit'

# Still missing at the old 12-attempt cutoff, then available.
: > "$LOG"
SCENARIO=slow "$work/scripts/npm-publish.sh" "$work/artifacts" >"$work/output" 2>&1
test "$(awk '/^sleep / { total += $2 } END { print total }' "$LOG")" = 600
test "$(grep -c '^pack @duxit/cli-darwin-arm64@' "$LOG")" = 13
test "$(tail -1 "$LOG")" = 'publish ./npm/duxit'

: > "$LOG"
SCENARIO=resume "$work/scripts/npm-publish.sh" "$work/artifacts"
test "$(grep -c '^publish ' "$LOG")" = 1
test "$(grep -c '^pack ' "$LOG")" = 6
test "$(tail -1 "$LOG")" = 'publish ./npm/duxit'

for scenario in broken empty; do
  : > "$LOG"
  if SCENARIO="$scenario" "$work/scripts/npm-publish.sh" "$work/artifacts" >"$work/output" 2>&1; then
    echo "Unexpected publish success for scenario $scenario" >&2
    exit 1
  fi
  grep -q 'Refusing to publish' "$work/output"
  test "$(grep -c '^publish ./npm/duxit$' "$LOG")" = 0
done

# A release candidate goes to `next`, a release to `latest`. The platform is in
# the package name, so its dash must not count.
for version in 1.2.3=latest 1.2.3-rc.1=next 1.2.3-beta-test.1=next; do
  for json in "$work"/npm/*/package.json; do
    node -e '
      const fs = require("node:fs");
      const [file, version] = process.argv.slice(1);
      fs.writeFileSync(file, JSON.stringify({ ...JSON.parse(fs.readFileSync(file, "utf8")), version }));
    ' "$json" "${version%=*}"
  done
  : > "$LOG"; : > "$LOG.publish"
  SCENARIO=delayed "$work/scripts/npm-publish.sh" "$work/artifacts" >"$work/output" 2>&1
  test "$(grep -c -- "--tag ${version#*=}$" "$LOG.publish")" = 7
  test "$(wc -l < "$LOG.publish")" -eq 7
done
