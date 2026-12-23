---
id: duxit/no-join-comma
severity: warning
# Tests assert on joined strings; they show nothing to users.
ignore: ["**/*.spec.*", "**/*.test.*"]
message: "`.join(\", \")` builds a list for people; use Intl.ListFormat"
---
Do not build lists for people with `.join(", ")`. Languages join lists in different ways
("a, b and c", "a, b et c", "a、b、c"). Use `Intl.ListFormat` (or a pipe that wraps it)
so the list follows the user's locale.

```check
ts.call: *.join(", ")
```

```fail ts
export const label = (names: string[]) => names.join(", ");
```

```fail
<p>{{ tags.join(", ") }}</p>
```

```pass ts
const list = new Intl.ListFormat('en', { type: 'conjunction' });
export const label = (names: string[]) => list.format(names);
export const csv = (cells: string[]) => cells.join(",");
```

```pass
<p>{{ tags | listFormat }}</p>
```

```fail js
const label = names => names.join(", ");
```

```pass mjs
export const csv = cells => cells.join(",");
```
