# Rule triage on real projects

This page records findings from running the default rules
(`@duxit/standard-rules` and `@duxit/angular`) on public projects.
Each fix has a test with a failing example and a nearby valid
counterexample. Record changes to a default severity or scope in the
[changelog](../CHANGELOG.md).

## Angular, December 2026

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

## React, Vue and Svelte, December 2026

"Not read" counts files with a `duxit/syntax-error`, before and after the
fixes below.

| Framework | Project | Commit | Files | Not read before | After |
| --- | --- | --- | --- | --- | --- |
| React | [calcom/cal.com](https://github.com/calcom/cal.com) | `ae027bb` | 5,102 | 1 | 1 |
| React | [excalidraw/excalidraw](https://github.com/excalidraw/excalidraw) | `c2afe49` | 946 | 1 | 1 |
| React | [alan2207/bulletproof-react](https://github.com/alan2207/bulletproof-react) | `9506629` | 440 | 0 | 0 |
| Vue | [hoppscotch/hoppscotch](https://github.com/hoppscotch/hoppscotch) | `f690151` | 1,602 | 23 | 1 |
| Vue | [vbenjs/vue-vben-admin](https://github.com/vbenjs/vue-vben-admin) | `872fa53` | 1,571 | 8 | 0 |
| Vue | [elk-zone/elk](https://github.com/elk-zone/elk) | `8b6ffc7` | 405 | 6 | 0 |
| Svelte | [huntabyte/shadcn-svelte](https://github.com/huntabyte/shadcn-svelte) | `bca34ee` | 3,405 | 0 | 0 |
| Svelte | [immich-app/immich](https://github.com/immich-app/immich) | `85f70ad` | 1,716 | 4 | 0 |
| Svelte | [open-webui/open-webui](https://github.com/open-webui/open-webui) | `8f8ff29` | 1,191 | 50 | 1 |

Almost all of these errors were false. Duxit now reads:

- `:deep()` and `:slotted()` in Vue styles, and `:global()` in Svelte styles
  and CSS Modules (most of the errors).
- Vue: `v-for="item, i of list"` without parentheses, UnoCSS attributes such as
  `gap-0.5`, and `<Transition>` closed with `</transition>`.
- Svelte: `{/* comment */ null}`, `{total! / 2}` and
  `{#each rows as Row[] as row}`.
- `@apply w-4 #{!important}` in SCSS, and `.d.ts` files.

The four that remain: an `index.html` that is an EJS template (Excalidraw), the
`@variant name (...)` form in Tailwind CSS (Cal.com), an extra `}` in a `.d.ts`
file (Hoppscotch) and a required parameter after an optional one (Open WebUI).
The last two are errors in the projects.

| Rule | Findings | Verdict | Change |
| --- | --- | --- | --- |
| `duxit/min-input-font-size` | 312 | Correct: a script checked the element behind each finding in a component. 299 are in Open WebUI, which uses small text in its forms. | None. |
| `duxit/no-zoom-lock` | 10 | Correct. | None. |
| `duxit/no-javascript-url` | 2 | Correct. | None. |
| `duxit/hover-needs-fallback` | 37 | 5 are false: they style `::-webkit-scrollbar`. | A rule that styles only a scrollbar is skipped. |
| `duxit/reduced-motion` | 76 | One points at `animation-play-state: paused`, which stops motion. Two only delay (see the limit below). | `paused` does not count as motion. |
| `duxit/no-px` | 3,454 | A sample of 30 is correct. About half are in one generated Tailwind file (Cal.com) and vendor CSS (Open WebUI). | None: ignore such files in `duxit.json`. |
| `duxit/no-join-comma` | 312 | A sample of 32 mixes text for users and for developers, as in the Angular projects. | None. It is a warning. |

To look for missed problems, a script put `tabindex="5"` on one element in each
of 2,982 components. Duxit found 2,973. The other 9 are not misses: 5 are inside
a string, and 4 are in files that Duxit skips (hidden folders and `.gitignore`).

Known limit: `animation: name 0s 0.4s forwards`, which waits but does not move,
still counts as motion. `@duxit/unslop` ran on all nine projects without a
failure, but its findings were not reviewed.

## Twelve new projects, December 2026

`1.0.0-rc.1` on projects that no rule or parser fix was made for: Bits UI, Appwrite Console,
Carbon Components Svelte, Directus, Element Plus, Slidev, Mantine, Outline, Documenso, Angular
Components, Ghostfolio and Taiga UI.

| | 1.0.0-rc.1 | After the fixes |
| --- | --- | --- |
| Files not fully checked | 60 | 12 |
| Other findings | | No change |

The Angular, Svelte, Vue or Sass compiler, or Mantine's PostCSS preset, accepts each form that is
now allowed. The 12 files left are in Angular Components: six Angular templates with a tag that is
not closed, and six Nunjucks templates, which Duxit does not support.
