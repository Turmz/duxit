---
id: duxit/i18n-id-exists
severity: error
files: ["**/*.html", "**/*.ts"]
options:
  files: ["**/*.xlf"]
---
Every custom message id (`i18n="@@cart.title"`) must exist in every translation file
of its project. The project's files are the XLF files under the nearest folder above
the template that has any, so in a monorepo each app is checked against its own files.
A missing id falls back to the source text, so some users see untranslated text and
nothing fails at build time until the translation is extracted again.

Option `files`: globs of the XLF files to check, relative to the project root.

```check
builtin: i18n-id-exists
```

```file src/locale/messages.xlf
<xliff version="1.2"><file><body>
  <trans-unit id="cart.title"><source>Cart</source></trans-unit>
</body></file></xliff>
```

```file src/locale/messages.nl.xlf
<xliff version="1.2"><file><body>
  <trans-unit id="cart.title"><source>Cart</source><target>Winkelwagen</target></trans-unit>
</body></file></xliff>
```

```fail
<h1 i18n="Cart page title@@cart.heading">Cart</h1>
```

```pass
<h1 i18n="Cart page title@@cart.title">Cart</h1>
<button i18n-title="@@cart.title" title="Cart">x</button>
```
