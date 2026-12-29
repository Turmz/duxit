# Built-in rules

duxit reports these itself. Project rules live in rule files (`.duxit/rules/*.md`).

## Standard rules

`duxit init` enables `@duxit/standard-rules` in new projects, and
`@duxit/angular` too if a `package.json` lists `@angular/core`. To opt in on an existing project, add `@duxit/standard-rules` to the
`plugins` array. Both plugins ship inside the binary and work independently.

The 16 [standard rules](../crates/duxit-core/plugins/standard-rules/) are
warnings, except `duxit/no-restricted-import`, which is an error. It reports
nothing until you set `paths`.

| Rule | What triggers it |
| --- | --- |
| `duxit/hover-needs-fallback` | `:hover` reveals something, with no `@media (hover: none)` fallback in the file. |
| `duxit/reduced-motion` | A transition or animation, with no `prefers-reduced-motion` query in the file. |
| `duxit/no-join-comma` | `.join(", ")`, which builds a list for people in one language only. |
| `duxit/no-restricted-import` | An import of a module listed in its `paths` option. |
| `duxit/no-positive-tabindex` | A positive static tab index changes keyboard order. |
| `duxit/click-needs-button` | A click handler on an element such as `div` or `span`, which a keyboard cannot reach. |
| `duxit/icon-button-name` | A button with only an icon and no name, such as `aria-label`. |
| `duxit/img-alt` | An `img` without `alt`. |
| `duxit/no-hidden-tabstop` | A link, form control or explicitly tabbable element has `aria-hidden="true"`. |
| `duxit/min-input-font-size` | Input, textarea or select text below 16px or 1rem can trigger automatic zoom on focus in iPhone Safari. |
| `duxit/no-zoom-lock` | A viewport disables user scaling or sets a maximum scale below 2. |
| `duxit/no-obsolete-html` | A presentation element such as `marquee`, `blink` or `center`. |
| `duxit/no-javascript-url` | A literal `javascript:` destination on a link or image map area. |
| `duxit/no-nested-light-dark` | Nested color choices, including references to a unique custom property defined with `light-dark()` in the same declaration block. |
| `duxit/i18n-attribute-exists` | An Angular translation marker such as `i18n-title` has no corresponding attribute or binding. |
| `duxit/no-legacy-animations` | An import of `@angular/animations` or one of its subpaths. |

For a small literal font size in a stylesheet, `duxit/min-input-font-size`
suggests `1rem` assuming a 16px root. A root font-size declaration in the
same stylesheet or component suppresses the preview. Inline attributes and utility classes still get advice
without a replacement. If `duxit/no-px` also applies, `--fix` can convert
`14px` to `0.875rem` while preserving the size. Increasing it to `1rem`
remains a separate decision.

The accessibility checks use static attributes on the element itself. They cannot
determine runtime focus order, ancestor visibility or the full CSS cascade.
For example, keep this project's legacy animation code out of the migration
warning and make blocked zoom an error in strict mode with these settings.

```json
{
  "plugins": ["@duxit/standard-rules"],
  "rules": {
    "duxit/no-legacy-animations": { "ignore": ["legacy/**"] },
    "duxit/no-zoom-lock": { "severity": "error" }
  }
}
```

Run `duxit test-rules` to verify every enabled example and
`duxit explain duxit/no-zoom-lock` to see the guidance for one rule.

## px sizes

`@duxit/no-px` is a plugin with one rule, for projects that use `rem`. `duxit init`
does not turn it on. `duxit/no-px` reports a px value in a style, or in an inline style in
a script, as an error. `--fix` converts it to `rem` where that is exact.

To keep thin lines in px and report every other px value, allow the
properties, not the value:

```json
{
  "plugins": ["@duxit/standard-rules", "@duxit/no-px"],
  "rules": { "duxit/no-px": { "allowProperties": ["border", "outline"] } }
}
```

## Unslop plugin

[`@duxit/unslop`](unslop.md) adds 14 errors, 25 warnings and ten visual review
questions for agents. Enable it explicitly in the plugins array.

## Angular plugin

The built-in plugin `@duxit/angular` (turn it on with `"plugins": ["@duxit/angular"]` in
`duxit.json`) has three rules. Their prose, options and fixtures are in
[`crates/duxit-core/plugins/angular/`](../crates/duxit-core/plugins/angular/):
`duxit/no-legacy-control-flow`, `duxit/i18n-id-exists` and
`duxit/no-menu-role-without-keys`. See `docs/phase-3.md`.

## Design tokens in styles, templates and scripts

Start with the [tested token rule](examples/generated-tokens.md). Its
`builtin: custom-property-defined` check reports the missing name where
you wrote it. Extend the rule's top-level `files` to include the languages
your team uses. For example, a component can set a property in a template
that its child reads in a stylesheet.

```yaml
files: ["src/**/*.{css,scss,html,ts,js,tsx,jsx,vue,svelte}"]
options:
  prefix: "--app-"
  sources: ["dist/tokens.css", "src/grid/Grid.html"]
  readers: ["src/**/*.scss"]
requires:
  - files: dist/tokens.css
    run: npm run build:tokens
```

- **Choose a prefix** when checking templates. Without one, Duxit checks
  every `--` name, including local properties in a separate component
  stylesheet. Add that stylesheet to `sources` if it supplies tokens.
- **List shared definitions** in `sources`. A parent template's
  `[style.--app-gap.px]="gap"` or a script's `setProperty("--app-gap", value)`
  can supply `var(--app-gap)` in a different file. Duxit also checks local
  definitions, imported styles, style attributes, Svelte directives such
  as `style:--app-gap={gap}` and style objects. Calling
  `setProperty("--app-gap", "")` removes the property.
  Keep the generated palette in [`requires`](#generated-inputs). Otherwise
  a matching parent file can satisfy `sources` when the palette is absent.
- **Find unused assignments** with the optional `readers` globs. A template
  or script assignment is flagged if the name has no stylesheet definition
  and neither the same file nor a matching reader uses it. Omit `readers`
  or set it to `[]` to check references alone.

The check sees `var()` and `VAR()` in declarations (including custom
property values), fallbacks, template attributes, Angular `@let` expressions,
script strings and component styles. It also checks literal names passed
to `getPropertyValue`. JavaScript escapes are decoded and diagnostics point
to the original source. Comments, quoted CSS strings in static styles and
plain text between tags are skipped.

For a name like `var(--app-size-#{$n})` or `var(--app-size-${n})`, Duxit
checks whether any definition starts with `--app-size-`. It cannot check
the suffix after the first dynamic part, a name with only the configured
prefix, or a name passed through a constant such as `setProperty(NAME, x)`.

## Generated inputs

A fresh checkout may lack the stylesheet that defines a project's design
tokens. Add `requires` to the rule's front matter so Duxit can tell the
developer how to build it before checking token names.

```yaml
options:
  prefix: "--app-"
  sources: ["dist/tokens.css"]
requires:
  - files: dist/tokens.css
    run: npm run build:tokens
```

[Copy the complete rule with tests](examples/generated-tokens.md).
Here `sources` tells the check where to read definitions. The rule's
top-level `files` selects the code to check. Each `requires` entry takes
a project-relative glob or a nonempty list of globs in `files`.
**Every glob** must match at least one file. Use separate entries for
different build commands. The optional `run` is advice only. Duxit never
executes it or checks how recently a file was built.

For local checks, name an ignored file or its folder explicitly
(`dist/*.css`) because broad searches skip ignored folders. Agent push
checks look in the outgoing commit first for each input glob. If there
are no matches, Duxit can read matching Git-ignored files on disk.
An ordinary untracked file still needs to be committed.

Supply a matching file in a fenced block labelled `file dist/tokens.css` before the
rule's fixtures. Run `duxit test-rules` to check the examples.

## duxit/missing-input

When a required input is missing, Duxit skips the rule and lists the
missing inputs and any build commands once, even across many files.
Only enabled rules that apply to a checked path can report this problem.
The report points to line 1 of the rule, or `duxit.json` for packaged
rules. Editors show it on the first line of the open file.

Two checks have implicit inputs. For `custom-property-defined`, a configured
`options.sources` needs at least one match across the whole option.
The same applies to `options.files` for `i18n-id-exists`. Built-in defaults
remain optional. Other checks, including JavaScript rules, can use these
option names freely and declare file dependencies with `requires`.
Duxit lists a glob shared with `requires` only once.

`custom-property-defined` also reports this problem if a file in `sources` or
`readers`, a stylesheet that the checked file imports, or CSS inside the checked file crashes the
parser. Without that code, correct tokens would look unknown.

The rule's configured severity applies. Advisory mode warns. Strict
errors block at `done`, `push` and `ci` and allow editing. Neither
`duxit-ignore` nor the baseline can hide this problem. `duxit baseline`
exits 2 without writing if any input is missing. Build the inputs or
correct their paths, then rerun the command.

## duxit/syntax-error

A file has a syntax error, is not valid UTF-8, or is nested too deeply (about 1,000 CSS blocks or
1,500 HTML tags; such a file can be valid). duxit could not fully parse it, so rules may miss
problems in it. One problem per template, `.ts` file or stylesheet.

Default severity: `warning`. Change it, or skip paths, in `duxit.json`:

```json
{ "rules": { "duxit/syntax-error": { "severity": "error", "ignore": ["legacy/**"] } } }
```

`"severity": "off"` turns it off. It can be baselined and ignored inline like any rule.

Some broken code crashes the parser. Then the message says "parser crashed on this code", and the
position is the start of that code. No rule runs on that file. This error is never baselined, and `duxit baseline` exits 2
without writing, because the known problems of that file would be lost.

The end of every report counts these files, also when the cap, the baseline or a `duxit-ignore`
comment hides the problem: "2 files were not fully checked". In JSON it is
`summary.notFullyChecked`. Files where this rule is off or ignored in `duxit.json` are not counted.
In strict mode, `"severity": "error"` makes such a file block, unless it is baselined or ignored inline.

## duxit/invalid-ignore

A `duxit-ignore` comment is wrong:

- it has no reason (`<!-- duxit-ignore acme/x -->`): the comment does **not** apply, so the
  original problem is reported too;
- it names no rule;
- it names a rule that is not loaded (a typo, or a rule that was removed).

Severity: `error`. Every exception must say why, so people and agents can judge it. Write:

```html
<!-- duxit-ignore opticaal/no-native-checkbox: legacy compare toggle, ticket UI-123 -->
```

This rule cannot itself be ignored inline, and `duxit baseline` does not record it.
