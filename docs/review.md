# Review questions for agents

Use a review question when the answer needs judgment. For example, a view
model might start two requests before the first one finishes. Ask the agent
to explain which response wins and point to the code or tests it checked.

Create `.duxit/review/view-model.md` in the project. You can copy the
[full example](examples/view-model.md) or start with one question.

```md
---
id: team/view-model-review
files: ["packages/**/view-model/src/**/*.ts", "apps/**/*ViewModel.ts"]
---
Can two loads finish out of order? Show how the code prevents an older
response from overwriting the latest selection.
```

- Give each checklist a unique `scope/name` ID. Use lowercase letters,
  digits and hyphens. Supply one glob or a list relative to the project root.
- Duxit reads Markdown files directly inside the folder in filename order.
  Post-edit hooks show each matching checklist once per project per edit,
  even on a clean file. MCP's `rules_for_file` also works for planned files.
  Both respect `ignore` in `duxit.json`. If a checklist cannot load,
  Duxit names the file alongside valid questions and rule summaries.
- The Markdown body goes to the agent. No severity, check or fixture is
  required. Questions produce no findings, baseline entries or exit status.
  Duxit cannot verify that the agent answered them.
- Review changes to these files as you would other agent instructions.
  Duxit's agent hooks protect the folder against direct agent edits.

## Share questions in a plugin

An enabled npm plugin can ship `.duxit/review/*.md` by default.
To use a different folder inside the package, name it explicitly in
`package.json`. For example, `"duxit": {"review": "review"}` enables
`review/*.md`. Otherwise Duxit leaves that folder alone.
Include the folder in the published package. A review-only plugin can
omit `rules`. Project questions appear first, followed by enabled plugins.
[Unslop](unslop-review.md) uses this format for its visual review.

## Require a test file

Copy [this example rule](examples/test-file-exists.md) into
`.duxit/rules/test-file-exists.md` and run `npx duxit test-rules`.
The opt-in `builtin: test-file-exists` check reports a regular finding when
no other file matches `options.pattern`.

For `packages/*/test/**/{name}Test.ts`, a source named `CartViewModel.ts`
needs a file such as `packages/shop/test/cart/CartViewModelTest.ts`.
Use globs in the directory portion and a literal filename with one
`{name}` placeholder. It expands to the source filename without its last
extension. In rule fixtures the source is `fixture.ts`, so put a
`file packages/shop/test/fixtureTest.ts` block before the passing fixture.

The wildcard after `packages/` accepts **any** package. If packages reuse
names, scope both `files` and `options.pattern` to one package per rule,
for example `packages/shop/src/**/*.ts` and `packages/shop/test/**/{name}Test.ts`.

Local checks include tracked tests even when a later `.gitignore` pattern
matches them. A deleted test no longer counts locally.
Push checks search the outgoing commit. A local uncommitted test can satisfy
a local check only. Duxit checks existence for each source in scope. Run a
full check to catch deleted tests whose source did not change. Keep the
review question about coverage, since even an empty test file counts.
