# Repository protection and releases (owner)

Goal: only the owner can merge into `master` and only the owner can publish to npm.
Claude's GitHub access cannot change repository settings, so the owner clicks these once.

## 1. Rulesets

GitHub → Turmz/duxit → **Settings → Rules → Rulesets → New ruleset → Import a ruleset**.
Import both files from `.github/rulesets/` (download them first):

- **`master.json` ("Protect master")**: no direct pushes, force pushes or deletion of
  `master`. Every change comes through a pull request with all 8 CI jobs green and every
  review thread resolved. Nobody bypasses it, also not the owner. There is no required
  approval, because GitHub does not let you approve your own pull request.
- **`tags.json` ("Release tags")**: only repository admins (the owner) may create, move or
  delete `v*` tags. A `v*` tag starts the npm release.

No import on a phone? Make the same rules by hand under **New ruleset → New branch ruleset**
and **New tag ruleset**.

On a free GitHub plan, rulesets in a *private* repository are saved but not enforced. They
are enforced once the repository is public.

## 2. Who can merge

Only people with write access can merge. Keep **Settings → Collaborators** empty. Other
people can still open pull requests from their forks, but they cannot merge them.

## 3. Actions settings

**Settings → Actions → General**:

- *Approval for running fork pull request workflows*: **Require approval for all external
  contributors**. A stranger's pull request then runs no CI until you click "Approve and run".
- *Workflow permissions*: **Read repository contents and packages permissions**, and leave
  "Allow GitHub Actions to create and approve pull requests" off.

Workflows from forks never get secrets, and duxit's CI uses `pull_request`, never
`pull_request_target`.

## 4. The `npm` environment (after the repository is public)

**Settings → Environments → New environment** named `npm`:

- **Required reviewers**: add yourself. Each release then waits for your "Approve" click
  before anything is published.
- **Deployment branches and tags**: *Selected branches and tags*, add the tag rule `v*`.
- **Environment secrets**: add `NPM_TOKEN` here. Then delete the repository secret
  `NPM_TOKEN` (**Secrets and variables → Actions**), so no other workflow can read it.

Required reviewers need a public repository on the free plan. In a private repository the
release still runs, with the repository secret and no approval step.

## 5. Make a release

1. The version is in `Cargo.toml` (`[workspace.package] version`) and every
   `npm/*/package.json`. `node npm/check.js` tells you if they differ. Run `node npm/check.js v0.6.0` to verify the proposed tag before publishing.
2. GitHub → **Releases → Draft a new release → Choose a tag**, type the matching version, for example `v0.6.0`, **Create new
   tag on publish**, target `master`, then **Publish release**. This creates the tag, so
   only you can do it.
3. **Actions → Release** runs: it checks the version, builds the 6 binaries and tests
   each one on its own platform in a local test registry. With the environment from
   step 4, it waits for your approval, then publishes the six `@duxit/cli-*` packages.
   Before publishing `@duxit/cli`, the job downloads each exact version with a fresh npm
   cache and checks that it contains a nonempty `duxit` or `duxit.exe`. This prevents
   early `npx` installs from caching a launcher without its platform package.
   If a download or check fails, the job waits 10, 20 and 30 seconds, then retries
   once a minute for up to ten minutes of waiting per package. If npm requires separate approvals, approve the binaries first. If a
   binary still fails verification, the job stops before submitting the launcher.
4. If npm reports `ETARGET` after publication, check the exact package version
   with e.g. `npm view @duxit/cli-darwin-arm64@0.6.0 version --prefer-online`.
   Once available, open the original Actions run and choose **Re-run jobs →
   Re-run failed jobs**. Keep the existing tag. The job skips versions already
   on npm and verifies all six downloads again before publishing the launcher.
   A retry runs the workflow from the original tag, including its retry limits.

After a release, **Actions → Published packages** installs the new version from npmjs.com
on all six platforms: `npx` with an empty cache, then a local install that must find a planted
problem. To run it for any version, choose **Run workflow**. To check only your own computer
(Ubuntu or macOS), run `node scripts/published.mjs 0.6.0`.

## Rehearse a release

**Actions → Release → Run workflow** on a branch does the checks, builds and tests of step 3, and
stops before publishing. A pull request that changes `release.yml`, `scripts/npm-*.sh`, `scripts/baseline-adoption.mjs`
or `npm/` does the same. The `publish` job runs only for a pushed tag.

### Record

| Version | Platform | Built | Release binary run before publishing | Installed from npmjs.com |
| --- | --- | --- | --- | --- |
| 0.6.0 | linux-x64 | Natively (musl) | Yes | Yes |
| 0.6.0 | linux-arm64 | Cross-built (zig) | No | Yes |
| 0.6.0 | darwin-arm64 | Natively | Yes | Yes |
| 0.6.0 | darwin-x64 | Cross-built | No | Yes |
| 0.6.0 | win32-x64 | Natively | Yes | Yes |
| 0.6.0 | win32-arm64 | Cross-built | No | Yes |

The last column is [this run](https://github.com/Turmz/duxit/actions/runs/51483895151), on 2026-12-24.
0.6.0 was the last release that published three binaries without running them. Its
[release run](https://github.com/Turmz/duxit/actions/runs/51474839634) verified all six binary
packages on npm before it published the launcher.

## Release candidate

A version with a dash, such as `1.0.0-rc.3`, is published under npm's `next` tag, so
`npm i @duxit/cli` keeps installing the last stable release. In step 5, tag `v1.0.0-rc.3` and select
**Set as a pre-release**. Try it in a project with `npm i -D @duxit/cli@next`. For the stable
release, change the version in `Cargo.toml`, `Cargo.lock` and every `npm/{duxit,cli-*}/package.json`,
and make a normal release. Then remove the old candidate from `next`, or `@duxit/cli@next` keeps
installing it:

```sh
npm login
npm dist-tag rm @duxit/cli next
```

### Checks for 1.0.0

Run on 2026-12-28 with a release build on Linux x64, unless the row says CI.

| Check | Result |
| --- | --- |
| All tests, clippy and rule fixtures | Pass. CI repeats them on Linux, macOS and Windows. |
| Fresh project from a test registry (`scripts/npm-smoke.sh`) | Pass. The release rehearsal in CI runs it on all six platforms. |
| Single-file performance test (under 100 ms) | Pass |
| Upgrade from 0.6.0, and rollback | With `@duxit/no-px` added, only the [documented changes](migration.md#from-060). 0.6.0 read the new baseline. |
| Upgrade from 0.4.2 | Only the [documented changes](migration.md#intentional-changes) |
| Bitwarden, ngx-admin and Angular RealWorld, compared with 0.6.0 | Bitwarden has 5 new `no-px` findings in inline styles in scripts. The new rules add 23, 15 and 7 warnings. Bitwarden and ngx-admin each lose one false `hover-needs-fallback` warning. |
| 42 public projects, compared with 1.0.0-rc.3 | No crash. With `@duxit/no-px` added, the only findings removed are 208 syntax errors, 54 hovers that only dim, and those in minified files. Two syntax errors are new, in files that already had one. The largest project (46,805 files) takes 3 seconds. |
| ESLint plugin tests | Pass |
| VS Code extension | CI runs it in a real VS Code. |

### Known limits

- **Very deep nesting is not fully checked.** The parsers stop at about 1,000 nested SCSS or CSS
  blocks and 1,500 nested HTML tags. Problems below that are missed. The report says that the
  file was not fully checked. For a hard failure, set
  `"duxit/syntax-error": { "severity": "error" }` under `rules`.
- **Server-side templates.** CSS and JavaScript files with template code (`{% if %}`) still give a
  syntax error. So does HTML where both sides of an `{% if %}` open the same element.
- **Clients without a live session.** Cursor, Windsurf, Antigravity, Copilot in VS Code and the
  cloud, and Cline in VS Code were tested only with [replayed events](clients.md).
- **Experimental features** are outside the [compatibility policy](compatibility.md#experimental-features).

## Publish the VS Code extension (owner)

CI checks the package on every pull request (`npm run check-package`): the listing fields, the
icon, the README links and the files inside. The extension has its own version, in
`editors/vscode/package.json`. Raise it for each upload.

Merge to `master` first, because the README picture comes from there. Then download the
`duxit-vscode` artifact from the green CI run on `master` and unzip it to get `duxit.vsix`.

**VS Code Marketplace.** At <https://marketplace.visualstudio.com/manage>, create the publisher
with the ID `duxit`, then **New extension → Visual Studio Code** and drop the file. This needs
no token. If the ID is taken, change `publisher` in `package.json`, make a new package
with `npm run package`, and use the new ID as the Open VSX namespace below.

**Open VSX** (Cursor, Windsurf and VSCodium). At <https://open-vsx.org>, sign in, sign the
publisher agreement and create an access token. Then, on Ubuntu or macOS, run this line alone,
paste the token and press Enter. The token is not shown or saved:

```sh
read -rs OVSX_PAT && export OVSX_PAT
```

After that:

```sh
npx ovsx create-namespace duxit
npx ovsx publish duxit.vsix
```

Afterwards, change the install steps in `docs/lsp.md`. Keep the `.vsix` steps there: they work
without a store.

## Token and Trusted Publishing

The npm token skips two-factor login (CI cannot type a code). npm turns these tokens off in
January 2027. The release is ready for its replacement, npm Trusted Publishing, and needs one
step from the owner:

1. On npmjs.com, open each of the seven packages → **Settings → Trusted publisher → GitHub
   Actions**. Enter user `Turmz`, repository `duxit`, workflow `release.yml` and environment `npm`.
2. Make the next release as usual. npm uses the trusted publisher where there is one, and
   `NPM_TOKEN` where there is not. Provenance is added automatically.
3. Check that npm used the trusted publisher for all seven packages. A wrong or missing one falls
   back to the token without a warning, and only Trusted Publishing adds provenance here. On Ubuntu
   or macOS, with the new version, each line must show an `https://` address:

   ```sh
   for p in cli cli-{linux,darwin,win32}-{x64,arm64}; do
     echo "$p $(npm view "@duxit/$p@<version>" dist.attestations.url)"
   done
   ```

4. Then delete the `NPM_TOKEN` secret, and its line in `release.yml`.

Trusted Publishing itself cannot be rehearsed: it works only for a real publish.
