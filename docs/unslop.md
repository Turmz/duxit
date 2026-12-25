# @duxit/unslop

**Experimental.** Severities, defaults and options can change in any
release. See the [compatibility policy](compatibility.md#experimental-features).

Opt in to 39 source checks and a [visual review checklist](unslop-review.md).
The plugin ships inside Duxit. Add `@duxit/unslop` to the existing plugins in
`duxit.json`. A project using all three built-in plugins might start here.

```json
{
  "plugins": ["@duxit/standard-rules", "@duxit/angular", "@duxit/unslop"],
  "mode": "advisory",
  "rules": {
    "unslop/no-heavy-type": { "options": { "maxWeight": 700 } },
    "unslop/consistent-spacing": { "scale": [4, 8, 12, 16, 24, 32, 48, 64] },
    "unslop/no-glassmorphism": { "severity": "off" },
    "unslop/no-emoji-label": { "severity": "error", "ignore": ["chat/**"] }
  }
}
```

Run `duxit test-rules` to check the bundled examples and `duxit check --cap 0`
to see the impact. Use `duxit explain unslop/no-heavy-type` to inspect active
options. Each option can go directly on the rule or under `options`. Keep
`severity` and `ignore` directly on the rule.

## Enforcement

In advisory mode all findings are warnings. To adopt gradually, run
`duxit baseline`, review and commit the baseline, and set `"mode": "strict"`.
Strict mode applies to **all** enabled plugins. New errors block the done,
push and CI phases. Edits still get feedback without blocking. Require
`duxit check` in CI for enforcement across clients. There are no automatic
design rewrites.

For agent feedback run `duxit init --agent claude`, [`duxit init --agent codex`](codex.md),
[`duxit init --agent gemini`](gemini.md) or [`duxit init --agent cursor`](cursor.md).
MCP's `rules_for_file` and the Claude, Codex, Gemini CLI and Cursor post-edit hooks
include ten review questions for HTML, JSX, TSX, Vue, Svelte, CSS and SCSS
files with active Unslop rules, even when the source passes. Script files
still receive inline template diagnostics without the visual checklist. The checklist asks the agent to inspect the UI. Duxit
does not take screenshots, verify the review or assign it an exit code.

## Coverage

- Checks read literal `class` and `className` values in HTML, Angular templates,
  JSX/TSX, Vue and Svelte. Common unprefixed Tailwind utilities and selected
  bracket values use the default scale. Variants such as `md:` and `hover:`,
  computed classes, theme overrides and inline style strings are outside scope.
- CSS and SCSS declarations, including supported Vue and Svelte style blocks,
  are grouped by their own declaration list. Duxit does not resolve selectors,
  inheritance, variables, Sass expressions or the cascade. Element-specific
  rules such as heading checks use markup. Dimensions use 16px per rem and
  4px per numeric spacing step. Zero spacing is always allowed. Single radii
  of 32px or more are treated as potential pills and skipped.
- Copy checks inspect leading literal text in common UI elements. Counts are
  per source file. Loops, conditional rendering and hidden elements can change
  what actually appears. Treat the results as prompts for a design decision.
- For example, `font-black` is a static weight, while a wordmark, glow, card,
  or animated gradient is inferred from specific names and combinations.
  Inspect the linked fixtures before enforcing a convention in a custom theme.

## 14 errors

| Rule | Guidance |
| --- | --- |
| [no-animated-gradient](../crates/duxit-core/plugins/unslop/no-animated-gradient.md) | Keep the gradient still |
| [no-breathing-glow](../crates/duxit-core/plugins/unslop/no-breathing-glow.md) | Remove the looping glow animation |
| [no-floating-decoration](../crates/duxit-core/plugins/unslop/no-floating-decoration.md) | Remove the floating animation from decoration |
| [no-gradient-text](../crates/duxit-core/plugins/unslop/no-gradient-text.md) | Use a solid text color |
| [no-gradient-wordmark](../crates/duxit-core/plugins/unslop/no-gradient-wordmark.md) | Use a flat wordmark |
| [no-heading-shimmer](../crates/duxit-core/plugins/unslop/no-heading-shimmer.md) | Remove the shimmer from the heading |
| [no-heavy-type](../crates/duxit-core/plugins/unslop/no-heavy-type.md) | Reduce the font weight to the configured maximum or below (`maxWeight: 600`) |
| [no-layout-animation](../crates/duxit-core/plugins/unslop/no-layout-animation.md) | Transition transform or opacity instead of layout properties |
| [no-negative-small-tracking](../crates/duxit-core/plugins/unslop/no-negative-small-tracking.md) | Restore normal spacing on small text (`maxSize: 14`) |
| [no-placeholder-links](../crates/duxit-core/plugins/unslop/no-placeholder-links.md) | Supply a destination or use a button for an action |
| [no-stretched-images](../crates/duxit-core/plugins/unslop/no-stretched-images.md) | Use object-contain or object-cover for the constrained image |
| [no-text-glow](../crates/duxit-core/plugins/unslop/no-text-glow.md) | Remove the glow and increase text contrast |
| [no-tracked-uppercase](../crates/duxit-core/plugins/unslop/no-tracked-uppercase.md) | Use sentence case and normal tracking |
| [no-transition-all](../crates/duxit-core/plugins/unslop/no-transition-all.md) | List only the properties that should transition |

## 25 warnings

| Rule | Guidance |
| --- | --- |
| [consistent-control-height](../crates/duxit-core/plugins/unslop/consistent-control-height.md) | Use a control height from the configured scale (`scale: [20, 24, 28, 32, 36, 40, 44, 48, 56]`) |
| [consistent-radius](../crates/duxit-core/plugins/unslop/consistent-radius.md) | Choose a radius on the configured scale (`scale: [2, 4, 6, 8, 12, 16, 24]`) |
| [consistent-spacing](../crates/duxit-core/plugins/unslop/consistent-spacing.md) | Choose a spacing value on the configured scale (`scale: [2, 4, 6, 8, 10, 12, 14, 16, 20, 24, 28, 32, 36, 40, 44, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 208, 224, 240, 256, 288, 320, 384]`) |
| [no-ai-buzzwords](../crates/duxit-core/plugins/unslop/no-ai-buzzwords.md) | Describe a concrete benefit (`phrases: ["unlock the power", "revolutionize your", "game-changing", "supercharge your", "seamlessly integrate"]`) |
| [no-arbitrary-z-index](../crates/duxit-core/plugins/unslop/no-arbitrary-z-index.md) | Choose a layer from the z-index scale |
| [no-background-blob](../crates/duxit-core/plugins/unslop/no-background-blob.md) | Remove the decorative blurred circle |
| [no-colored-shadow](../crates/duxit-core/plugins/unslop/no-colored-shadow.md) | Try a neutral shadow |
| [no-decorative-gradient](../crates/duxit-core/plugins/unslop/no-decorative-gradient.md) | Consider a flat background |
| [no-decorative-sparkles](../crates/duxit-core/plugins/unslop/no-decorative-sparkles.md) | Remove the decorative sparkle |
| [no-emoji-label](../crates/duxit-core/plugins/unslop/no-emoji-label.md) | Use a consistent icon and a descriptive label |
| [no-excessive-divider](../crates/duxit-core/plugins/unslop/no-excessive-divider.md) | Consider separating sections with whitespace (`maxDividers: 3`) |
| [no-excessive-duration](../crates/duxit-core/plugins/unslop/no-excessive-duration.md) | Shorten the transition (`maxMs: 500`) |
| [no-excessive-font-families](../crates/duxit-core/plugins/unslop/no-excessive-font-families.md) | Reuse an existing font family (`maxFamilies: 2`) |
| [no-excessive-font-weights](../crates/duxit-core/plugins/unslop/no-excessive-font-weights.md) | Reuse an existing font weight (`maxWeights: 2`) |
| [no-excessive-pill](../crates/duxit-core/plugins/unslop/no-excessive-pill.md) | Reduce the number of pill labels (`maxPills: 3`) |
| [no-excessive-shadow](../crates/duxit-core/plugins/unslop/no-excessive-shadow.md) | Reduce the number of shadow layers (`maxLayers: 2`) |
| [no-glassmorphism](../crates/duxit-core/plugins/unslop/no-glassmorphism.md) | Consider an opaque surface |
| [no-infinite-animation](../crates/duxit-core/plugins/unslop/no-infinite-animation.md) | Limit the animation to a finite number of cycles |
| [no-italic-heading](../crates/duxit-core/plugins/unslop/no-italic-heading.md) | Consider an upright heading |
| [no-neon-border](../crates/duxit-core/plugins/unslop/no-neon-border.md) | Use a quieter border |
| [no-nested-card](../crates/duxit-core/plugins/unslop/no-nested-card.md) | Use spacing to separate the inner content |
| [no-screen-height](../crates/duxit-core/plugins/unslop/no-screen-height.md) | Use `dvh` for a full-screen height |
| [no-unnecessary-pulse](../crates/duxit-core/plugins/unslop/no-unnecessary-pulse.md) | Reserve pulsing for live status |
| [no-uppercase-heading](../crates/duxit-core/plugins/unslop/no-uppercase-heading.md) | Write the heading in sentence case |
| [visible-focus](../crates/duxit-core/plugins/unslop/visible-focus.md) | Replace the removed outline with a `focus-visible` style |

## Credit

The design guidance and review checklist adapt [Unslop](https://github.com/heydamir/unslop)
by [Damir Sokolovsky](https://heydamir.design), licensed under
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Duxit adds its own
checks, thresholds and examples and rewrites the guidance for source review.
This independent adaptation has no implied endorsement.

The ideas for `no-arbitrary-z-index`, `no-screen-height` and `visible-focus` come from
[UI Skills](https://github.com/ibelick/ui-skills) by Julien Thibeaut (MIT).
