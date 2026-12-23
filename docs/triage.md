# Rule triage on real projects

This page records findings from running the default rules
(`@duxit/standard-rules` and `@duxit/angular`) on public Angular projects.
Each fix has a test with a failing example and a nearby valid
counterexample. Record changes to a default severity or scope in the
[changelog](../CHANGELOG.md).

## December 2026

Projects, checked with `duxit check .` and default settings:

| Project | Commit | Files |
| --- | --- | --- |
| [bitwarden/clients](https://github.com/bitwarden/clients) | `c112c86` | 8,908 |
| [akveo/ngx-admin](https://github.com/akveo/ngx-admin) | `dc6a442` | 422 |
| [angular-realworld-example-app](https://github.com/gothinkster/angular-realworld-example-app) | `a7a19c5` | 62 |

| Rule | Findings | Verdict | Change |
| --- | --- | --- | --- |
| `duxit/syntax-error` | 11 | All 7 in Bitwarden are false: Tailwind class bindings such as `[class.tw-h-1/2]` (2), Tailwind `@apply` in CSS (4) and a top-level `return` in a CommonJS `.js` script (1). The 4 in ngx-admin come from minified vendor CSS. | Parser fixes: Bitwarden now has none. Tests: `accepts_tailwind_class_bindings`, `scss_parses_and_recovers`, `javascript_imports_and_spans`. |
| `duxit/no-join-comma` | 85 | 6 in test files are false. Many others build developer text: thrown errors, logs, CLI help and CSS selector lists. | Test files (`*.spec.*`, `*.test.*`) are out of scope. The default severity is now a warning. |
| `duxit/no-px` | 1,301 | 828 in ngx-admin come from minified vendor stylesheets. The rest are correct. | The [README](../README.md#upgrading-an-existing-project) bundle example now ignores `**/*.min.css`. With it, ngx-admin goes from 901 to 73. |
| `duxit/no-legacy-control-flow` | 714 | Correct. | None. |
| `duxit/reduced-motion` | 17 | Correct; 2 come from minified vendor CSS. | None. |
| `duxit/hover-needs-fallback` | 9 | Correct; 6 come from minified vendor CSS. | None. |
| `duxit/no-legacy-animations` | 9 | Correct. | None. |
| `duxit/no-zoom-lock` | 3 | Correct. | None. |

Known limits: a stylesheet that uses both `@apply` and Sass
`@forward ... as name-*` still gives a syntax error, and so does
`@import "tailwindcss" prefix(tw)`.

`duxit/no-join-comma` is now a warning: most remaining findings build text
for developers, and Duxit cannot tell them apart from text for users. To
keep it blocking, set `"duxit/no-join-comma": {"severity": "error"}` in
`duxit.json`.
