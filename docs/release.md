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
   `npm/*/package.json`. `node npm/check.js` tells you if they differ. Run `node npm/check.js v0.4.1` to verify the proposed tag before publishing.
2. GitHub → **Releases → Draft a new release → Choose a tag**, type the matching version, for example `v0.4.1`, **Create new
   tag on publish**, target `master`, then **Publish release**. This creates the tag, so
   only you can do it.
3. **Actions → Release** runs: it checks the version, builds the 6 binaries and tests
   linux-x64, darwin-arm64 and win32-x64 in a local test registry. With the environment from
   step 4, it waits for your approval, then publishes the six `@duxit/cli-*` packages.
   Before publishing `@duxit/cli`, the job downloads each exact version with a fresh npm
   cache and checks that it contains a nonempty `duxit` or `duxit.exe`. This prevents
   early `npx` installs from caching a launcher without its platform package.
   If a download or check fails, the job waits 10, 20 and 30 seconds, then retries
   once a minute for up to ten minutes of waiting per package. If npm requires separate approvals, approve the binaries first. If a
   binary still fails verification, the job stops before submitting the launcher.
4. If npm reports `ETARGET` after publication, check the exact package version
   with e.g. `npm view @duxit/cli-darwin-arm64@0.4.1 version --prefer-online`.
   Once available, open the original Actions run and choose **Re-run jobs →
   Re-run failed jobs**. Keep the existing tag. The job skips versions already
   on npm and verifies all six downloads again before publishing the launcher.
   A retry runs the workflow from the original tag, including its retry limits.

Check: `npm view @duxit/cli version` shows the new version, and `npm i -D @duxit/cli` works in a
project.

## Token

The npm token skips two-factor login (CI cannot type a code). npm turns these tokens off in
January 2027. Before that, move to npm Trusted Publishing: on npmjs.com, each package →
Settings → Trusted publisher → GitHub Actions, workflow `release.yml`, environment `npm`.
Then give the publish job `permissions: id-token: write` and remove `NPM_TOKEN`.

There is no npm provenance yet: add `--provenance` to `scripts/npm-publish.sh` once the
repository is public.
