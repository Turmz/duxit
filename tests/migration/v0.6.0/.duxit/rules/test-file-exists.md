---
id: team/view-model-test
severity: error
files: ["packages/**/view-model/src/**/*.ts", "apps/**/*ViewModel.ts"]
options:
  pattern: "packages/*/test/**/{name}Test.ts"
---
Add a matching test file for each view model. For example,
`CartViewModel.ts` needs a `CartViewModelTest.ts` under a package's test folder.

```check
builtin: test-file-exists
```

```fail ts
export class CartViewModel {}
```

```file packages/shop/test/fixtureTest.ts
// The fixture source is called fixture.ts.
```

```pass ts
export class CartViewModel {}
```
