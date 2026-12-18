# Windows

duxit runs on Windows x64 and arm64. `npm i -D @duxit/cli` installs `@duxit/cli-win32-x64` or
`@duxit/cli-win32-arm64`, which ship `duxit.exe`. The binaries use a static C runtime, so no
Visual C++ Redistributable is needed.

## What is different on Windows

- Paths in the output use `/`, the same as on Linux and macOS. Baselines and `duxit.json`
  globs are the same on every OS.
- duxit reads CRLF files the same as LF files (test `crlf_files_give_the_same_problems`).
- Terminal links (OSC 8) are on only in Windows Terminal (`WT_SESSION`). The old console
  prints escape codes as text.
- The VS Code extension runs `duxit.exe` from `node_modules/@duxit/cli-win32-<arch>/`,
  because npm's `.bin` folder has only shell and `.cmd` shims on Windows.
- The agent guard compares protected names without case (also on macOS), because the file
  system ignores case: `DUXIT.JSON` is `duxit.json`.

## How it is tested

The owner has no Windows machine, so GitHub's `windows-latest` runner does the testing:

- **windows-latest** job: `cargo fmt`, `clippy -D warnings` and every test.
- **npm install (windows-latest)** job: the release build is published to a local test
  registry, installed with npm and run like a user. Then it opens a real VS Code 1.91.0 with the
  extension (a diagnostic, its quick fix and a restart), and runs the GitHub Action with a
  `.bin/duxit` shell shim, as npm makes on Windows.
- **build (win32-arm64)** job: the arm64 release build compiles. There is no Windows arm64
  runner, so this binary is never run.
- The unit test `windows_uris_and_paths` checks drive letters, encoded colons and network
  shares on every OS.

`.gitattributes` checks out text files with LF on every OS, so test fixtures match byte for
byte.

## Known gaps

- The arm64 binary is built but not run.
- Claude Code hooks on Windows are not tested. `duxit init --agent claude` writes a hook
  command for a POSIX shell (`"$CLAUDE_PROJECT_DIR"/node_modules/.bin/duxit`). Claude Code
  on Windows runs hooks in Git Bash, as far as I know.
- Symlink tests run on Unix only: making links on Windows needs extra rights.
