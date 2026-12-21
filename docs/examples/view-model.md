---
id: team/view-model-review
files: ["packages/**/view-model/src/**/*.ts", "apps/**/*ViewModel.ts"]
---
Before finishing a view model change, answer each question and say what you checked.

1. Can two loads finish out of order? What stops an older result replacing the current one?
2. When the input, route or selection changes, do errors, violations, chosen IDs and previews reset?
3. Can pressing Enter and clicking Save start two writes? Is the guard set before the first `await`?
4. If an action removes or disables the focused control, where does focus move?
5. Which tests exercise the new repository methods, endpoints and view model branches?
