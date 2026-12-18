# CI: the duxit GitHub Action

`action.yml` in this repository runs `duxit check --format github`. Each problem becomes a
GitHub annotation, so it shows as a note on the changed line in the pull request's "Files
changed" tab, and in the run summary. The step fails when `duxit check` would exit 1
(strict mode, a new error), exactly as on the command line.

## Use it

```yaml
# .github/workflows/duxit.yml in your repository
name: duxit
on: pull_request
jobs:
  duxit:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with:
          fetch-depth: 0 # so duxit can list rule and config changes (docs/phase-4.md)
      - run: npm ci # optional: then the action uses your project's duxit
      - uses: Turmz/duxit@master
        with:
          working-directory: frontend # the folder with duxit.json
```

| Input | Default | What |
|---|---|---|
| `working-directory` | `.` | The folder with `duxit.json` (or below it). |
| `args` | | More arguments for `duxit check`, for example `--changed` (see below). |
| `version` | `latest` | The npm version to run when the project has no `node_modules/.bin/duxit`. |
| `command` | | A duxit binary to run instead, for testing a build. Give an absolute path: a relative one is resolved from `working-directory`. |

The action runs the project's duxit when there is one: `node_modules/.bin/duxit` in the
working directory or a folder above it, up to the repository root (npm workspaces hoist it
there). Else it runs `duxit` from the npm package `@duxit/cli@<version>` (with `npx`).

### Full history for `--changed`

`actions/checkout` fetches only one commit by default. Then duxit has no branch to compare
with, so it cannot tell what a PR changed:

- `--changed` stops with an error that asks for `fetch-depth: 0` (it does not quietly check
  nothing);
- a plain check runs, but prints a note that it cannot list rule and config changes.

Set `fetch-depth: 0` on the checkout step, as in the example above.

In a pull request, duxit compares with the branch the PR targets (`GITHUB_BASE_REF`, for
example `origin/release`), not with `main`. If that branch was not fetched, `--changed`
stops with an error.

Annotation paths are relative to the repository (`GITHUB_WORKSPACE`), so they point at the
right file when `duxit.json` is in a subfolder.

## While this repository is private

Another repository can use `Turmz/duxit@master` only if this repository allows it: in
this repository, Settings → Actions → General → Access → "Accessible from repositories owned
by the user 'Turmz'". That works only for repositories that you own. For a repository with
another owner, run the same command without the action:

```yaml
      - run: npx duxit check --format github
        working-directory: frontend
```

## Without GitHub

`duxit check --format github` only prints lines like
`::error file=frontend/src/a.scss,line=2,col=12,endLine=2,endColumn=16,title=duxit/no-px::...`.
Other CI systems need `duxit check` (text) or `--format json`.

## Tests

- `github_format_annotates_from_the_repository_root` (CLI): paths from `GITHUB_WORKSPACE`, a
  project in a subfolder, exit code 1 in strict mode.
- CI (`npm install` jobs) runs the action from this repository (`uses: ./`) on a small
  project with one problem.

## Known gaps

- GitHub shows at most 10 error and 10 warning annotations per step, and 50 per job; the log
  has all problems.
- No version tags yet (`@v0`); use `@master` until the first release.
