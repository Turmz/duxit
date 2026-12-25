# Import rules from OpenPurpose

> **Experimental.** Tested with a [synthetic export](../tests/openpurpose/export.json)
> that OpenPurpose's own parser accepts (format version 1), not yet with the export of a
> running server. It can change in any release.

[OpenPurpose](https://github.com/openstuff-dev/open-purpose) holds guidelines for people and
agents. `duxit import` finds the guidelines that contain a Duxit check, and turns each one into
a [rule file](rules.md) that waits for review.

## Write the rule in OpenPurpose

Add the check and its examples to a section of a **Guidelines** or **Learnings** document. The
blocks are the same as in a Duxit rule file:

````md
Moving text is hard to read.

```check
template.element: marquee
```

```fail
<marquee>Sale</marquee>
```

```pass
<p>Sale</p>
```
````

| In OpenPurpose | In the rule |
| --- | --- |
| Section heading | `message`, and the ID: "No marquee" in organization `acme` is `acme/no-marquee` |
| Section text | The text of the rule, its check and its examples |
| Path patterns of the scope | `files`. Paths start at the folder of `duxit.json`, and upper and lower case must match. Patterns with `!` at the start, `(` or `[` are refused |
| (none) | `severity: warning`. Raise it in `duxit.json` |

## Import

In OpenPurpose, download the JSON file under **Settings → Export and import**. From a Markdown
(.zip) export, use its `manifest.json`. Then, on Ubuntu and macOS:

```sh
npx duxit import openpurpose.json --project acme/shop
npx duxit accept acme--no-marquee
```

Without `--project`, Duxit reads `project` from the `.openpurpose.json` beside `duxit.json`. The
organization can be left out when only one project in the export has that name, and old names work
too. It imports what applies to that project: its own guidelines, and those of its organization and
workspace. It never guesses the project.

The import reads one local file and does not contact OpenPurpose. `duxit check` never needs the
export. An export can hold private content, so do not commit it.

## What happens to each section

| Situation | Result |
| --- | --- |
| No `check` block | Counted, not imported. It is guidance for people and agents. |
| New rule, and its examples pass | Saved in `.duxit/proposals/`. It is not active until a person runs `duxit accept`. |
| The same text is already active or pending, and no other text is pending | Unchanged. You can repeat an import. |
| An active rule has the same ID and other text | Saved as a proposal. Accepting it replaces the active rule, including your local edits. Compare the two first. |
| A pending proposal has the same ID and other text | Refused. The pending text stays. Accept it or delete it, then import again. |
| An example is missing or gives the wrong result | Refused, with the reason. |
| The scope is limited to some repositories or stacks | Imported with a note, because a rule file cannot say this. With paths and stacks, the rule covers only the paths. OpenPurpose applies it to those paths and to every project with that stack. |
| The scope has no paths, repositories or stacks | Imported with a note: the rule applies to the whole project. In OpenPurpose, such a scope applies only on request. |
| A path pattern matches no file here | Imported with a note, because the rule would check nothing. |
| Two sections give the same ID | Both refused. Rename the headings. |
| The section has control or invisible characters | Refused, because they can hide text from the reviewer. |
| Archived section or scope, disabled document | Left out. |

One refused rule does not stop the others. The exit code is 0 when every rule was imported or
unchanged, 1 when a rule was refused, and 2 when Duxit cannot read the export or does not know
the project. A rule that is later removed from OpenPurpose stays in your repository: delete its
file yourself.

## Why there is no `openPurpose` setting

A setting in `duxit.json` that reads rules from a server would make a check depend on that
server: the same commit could pass today and fail tomorrow, and a check could not run offline.
With an import, each policy change is a file in a pull request.
