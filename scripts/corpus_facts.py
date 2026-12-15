#!/usr/bin/env python3
"""Generate expected-facts files for the synthetic parser corpus.

This is an independent oracle: small hand-written scanners, no parser library.
The output is committed next to each corpus file as `<file>.facts` and is
reviewed by hand. The Rust harness compares each candidate parser against it.

Fact line format:  <kind> <name> <line>:<col>
  line and col are 1-based; col counts Unicode scalar values (chars), not bytes.

Fact kinds
  templates  element, attr, attr-value, block, i18n-id, icu
             (`attr-value` is `<name>=<value>` for static `type` and `role`)
  ts         import, import-type, class, decorator, template-url,
             inline-template, and tpl-<template kind> for inline templates
  scss       use, forward, import, mixin, function, include, var-use,
             prop-def, px, media-feature

Usage:  python3 -I scripts/corpus_facts.py [--check] [--self-test]
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent / "tests" / "corpus"

BLOCK_KEYWORDS = {
    "if", "else", "for", "empty", "switch", "case", "default",
    "defer", "placeholder", "loading", "error", "let",
}

# Attributes whose static value the v0 rules read (`no-native-checkbox`,
# `no-menu-role-without-keys`).
VALUE_ATTRS = {"type", "role"}

# Angular's tag content types (html_tags.ts). `title` is raw text in HTML but
# normal content inside <svg>.
RAW_TEXT = {"script", "style", "textarea"}
RAW_TEXT_OUTSIDE_SVG = {"title"}

ICU_START = re.compile(r"\{\s*([A-Za-z_][\w.]*)\s*,\s*(plural|select)\s*,")
BLOCK_START = re.compile(r"@([a-z]+)\b")
TAG_NAME = re.compile(r"<([A-Za-z][\w:.-]*)")
ATTR_NAME = re.compile(r"[^\s=>/\"']+")
UNQUOTED_VALUE = re.compile(r"[^\s>]+")
ICU_CASE = re.compile(r"[^\s{}]+")
TAG_START = re.compile(r"</?[A-Za-z]")


class Pos:
    """Maps a char index in `text` to "line:col", with an optional base."""

    def __init__(self, text, base_line=1, base_col=1):
        self.starts = [0]
        for i, ch in enumerate(text):
            if ch == "\n":
                self.starts.append(i + 1)
        self.base_line = base_line
        self.base_col = base_col

    def at(self, idx):
        lo, hi = 0, len(self.starts) - 1
        while lo < hi:
            mid = (lo + hi + 1) // 2
            if self.starts[mid] <= idx:
                lo = mid
            else:
                hi = mid - 1
        col = idx - self.starts[lo]
        if lo == 0:
            return f"{self.base_line}:{self.base_col + col}"
        return f"{self.base_line + lo}:{col + 1}"


# ---------------------------------------------------------------- templates


def template_facts(src, pos, prefix=""):
    facts = []
    n = len(src)
    svg_depth = 0

    def add(kind, name, idx):
        facts.append(f"{prefix}{kind} {name} {pos.at(idx)}")

    def interpolation_end(i):
        """`i` is at `{{`. Angular ends an unclosed interpolation early at the
        next tag start, so a typo does not swallow the rest of the file."""
        close = src.find("}}", i + 2)
        tag = TAG_START.search(src, i + 2)
        if tag and (close < 0 or tag.start() < close):
            return tag.start()
        return n if close < 0 else close + 2

    def scan_text(i, stop_at_brace=False):
        """Scan text content. Returns the index after the stop."""
        nonlocal svg_depth
        depth = 0
        while i < n:
            if src.startswith("<!--", i):
                end = src.find("-->", i + 4)
                i = n if end < 0 else end + 3
            elif src.startswith("</", i):
                end = src.find(">", i)
                name = src[i + 2:n if end < 0 else end].strip().lower()
                if name == "svg" and svg_depth > 0:
                    svg_depth -= 1
                i = n if end < 0 else end + 1
            elif src[i] == "<" and i + 1 < n and src[i + 1].isalpha():
                i = scan_tag(i)
            elif src.startswith("{{", i):
                i = interpolation_end(i)
            elif src[i] == "{":
                m = ICU_START.match(src, i)
                if m:
                    add("icu", m.group(2), i)
                    i = scan_icu_cases(m.end())
                elif stop_at_brace:
                    depth += 1
                    i += 1
                else:
                    i += 1
            elif src[i] == "}" and stop_at_brace:
                if depth == 0:
                    return i + 1
                depth -= 1
                i += 1
            elif src[i] == "@":
                m = BLOCK_START.match(src, i)
                if m and m.group(1) in BLOCK_KEYWORDS:
                    add("block", m.group(1), i)
                    i = skip_block_header(m.end(), m.group(1))
                else:
                    i += 1
            else:
                i += 1
        return i

    def skip_block_header(i, keyword):
        """Skip a block's parameters, so `@if (a<b)` is not read as a tag.
        `(...)` is balanced and may hold quoted strings; `@let` runs to `;`."""
        j = i
        while j < n and src[j] in " \t":
            j += 1
        if keyword == "let":
            stop, depth = ";", None
        elif j < n and src[j] == "(":
            stop, depth = ")", 0
        else:
            return i
        while j < n:
            c = src[j]
            if c in "'\"`":
                end = src.find(c, j + 1)
                j = n if end < 0 else end + 1
                continue
            if depth is None:
                if c == stop:
                    return j + 1
            elif c == "(":
                depth += 1
            elif c == ")":
                depth -= 1
                if depth == 0:
                    return j + 1
            j += 1
        return n

    def scan_icu_cases(i):
        while i < n:
            while i < n and src[i].isspace():
                i += 1
            if i >= n:
                return i
            if src[i] == "}":
                return i + 1
            m = ICU_CASE.match(src, i)
            if not m:
                return i + 1
            i = m.end()
            while i < n and src[i].isspace():
                i += 1
            if i < n and src[i] == "{":
                i = scan_text(i + 1, stop_at_brace=True)
        return i

    def scan_tag(i):
        nonlocal svg_depth
        start = i
        m = TAG_NAME.match(src, i)
        name = m.group(1)
        add("element", name, start)
        i = m.end()
        self_closed = False
        while i < n:
            while i < n and src[i].isspace():
                i += 1
            if i >= n:
                return i
            if src[i] == ">":
                i += 1
                break
            if src.startswith("/>", i):
                i += 2
                self_closed = True
                break
            m = ATTR_NAME.match(src, i)
            if not m:
                i += 1
                continue
            aname = m.group(0)
            astart = i
            add("attr", aname, astart)
            i = m.end()
            while i < n and src[i].isspace():
                i += 1
            value = None
            if i < n and src[i] == "=":
                i += 1
                while i < n and src[i].isspace():
                    i += 1
                if i < n and src[i] in "\"'":
                    q = src[i]
                    end = src.find(q, i + 1)
                    end = n if end < 0 else end
                    value = src[i + 1:end]
                    i = end + 1
                else:
                    m2 = UNQUOTED_VALUE.match(src, i)
                    if m2:
                        value = m2.group(0)
                        i = m2.end()
            if (aname == "i18n" or aname.startswith("i18n-")) and value and "@@" in value:
                add("i18n-id", value.split("@@", 1)[1].strip(), astart)
            if aname.lower() in VALUE_ATTRS and value is not None and value.strip():
                add("attr-value", f"{aname.lower()}={value.strip()}", astart)
        lower = name.lower()
        if self_closed:
            return i
        if lower == "svg":
            svg_depth += 1
        raw = lower in RAW_TEXT or (lower in RAW_TEXT_OUTSIDE_SVG and svg_depth == 0)
        if raw:
            end = src.lower().find(f"</{lower}", i)
            i = n if end < 0 else end
        return i

    scan_text(0)
    return facts


# ---------------------------------------------------------------- typescript


def blank_ts(src):
    """Return (code, nostr), both the same length as `src`.

    code:  comments replaced with spaces; strings kept.
    nostr: also string and template-literal *text* replaced with spaces (the
           quotes stay); code inside `${...}` stays.
    Regex literals are not handled (the corpus has none).
    """
    code = list(src)
    nostr = list(src)
    n = len(src)

    def blank(buf, a, b):
        for j in range(a, b):
            if buf[j] != "\n":
                buf[j] = " "

    # Stack of contexts: "code" (with a brace depth) or "tpl" (template text).
    stack = [["code", 0]]
    i = 0
    while i < n:
        ctx = stack[-1]
        c = src[i]
        if ctx[0] == "tpl":
            if c == "\\":
                blank(nostr, i, min(i + 2, n))
                i += 2
            elif c == "`":
                stack.pop()
                i += 1
            elif src.startswith("${", i):
                stack.append(["code", 0])
                i += 2
            else:
                blank(nostr, i, i + 1)
                i += 1
            continue
        if src.startswith("//", i):
            end = src.find("\n", i)
            end = n if end < 0 else end
            blank(code, i, end)
            blank(nostr, i, end)
            i = end
        elif src.startswith("/*", i):
            end = src.find("*/", i + 2)
            end = n if end < 0 else end + 2
            blank(code, i, end)
            blank(nostr, i, end)
            i = end
        elif c in "'\"":
            j = i + 1
            while j < n and src[j] != c and src[j] != "\n":
                j += 2 if src[j] == "\\" else 1
            blank(nostr, i + 1, min(j, n))
            i = j + 1
        elif c == "`":
            stack.append(["tpl", 0])
            i += 1
        elif c == "{":
            ctx[1] += 1
            i += 1
        elif c == "}":
            if ctx[1] == 0 and len(stack) > 1:
                stack.pop()  # end of ${...}
            else:
                ctx[1] -= 1
            i += 1
        else:
            i += 1
    return "".join(code), "".join(nostr)


def matching_paren(text, open_idx):
    """Index of the ')' that closes the '(' at open_idx (text has no strings)."""
    depth = 0
    for j in range(open_idx, len(text)):
        if text[j] == "(":
            depth += 1
        elif text[j] == ")":
            depth -= 1
            if depth == 0:
                return j
    return len(text)


def string_end(src, start, quote):
    """Index of the closing quote; None if a backtick string has `${`."""
    j = start
    while j < len(src):
        if src[j] == "\\":
            j += 2
            continue
        if quote == "`" and src.startswith("${", j):
            return None
        if src[j] == quote:
            return j
        j += 1
    return None


IMPORT_KW = re.compile(r"^[ \t]*(import)\s", re.M)
IMPORT_STMT = re.compile(r"import\s+(type\s+)?(?:[^'\";=]*?\bfrom\s*)?(['\"])", re.S)
CLASS = re.compile(r"(?<![\w$.])class\s+([A-Za-z_$][\w$]*)")
DECORATOR = re.compile(r"(?<![\w$.@])@([A-Za-z_$][\w$]*)\s*\(")
COMPONENT = re.compile(r"(?<![\w$.@])@Component\s*\(")
TEMPLATE_URL = re.compile(r"(?<![\w$.])templateUrl\s*:\s*(['\"])")
TEMPLATE = re.compile(r"(?<![\w$.])template\s*:\s*([`'\"])")


def ts_facts(src):
    facts = []
    pos = Pos(src)
    code, nostr = blank_ts(src)

    # Imports: one statement at a time, either quote style, side effects too.
    for kw in IMPORT_KW.finditer(nostr):
        m = IMPORT_STMT.match(code, kw.start(1))
        if not m:
            continue  # `import x = require(...)` or not an import
        q = m.group(2)
        end = string_end(src, m.end(), q)
        if end is None:
            continue
        kind = "import-type" if m.group(1) else "import"
        facts.append(f"{kind} {src[m.end():end]} {pos.at(kw.start(1))}")

    for m in CLASS.finditer(nostr):
        if m.group(1) not in ("extends", "implements"):
            facts.append(f"class {m.group(1)} {pos.at(m.start(1))}")

    for m in DECORATOR.finditer(nostr):
        facts.append(f"decorator {m.group(1)} {pos.at(m.start())}")

    # templateUrl / template only inside @Component(...), as the adapters do.
    for comp in COMPONENT.finditer(nostr):
        open_idx = comp.end() - 1
        close_idx = matching_paren(nostr, open_idx)
        region = nostr[:close_idx]
        for m in TEMPLATE_URL.finditer(region, open_idx):
            q = m.group(1)
            end = string_end(src, m.end(), q)
            if end is not None:
                facts.append(f"template-url {src[m.end():end]} {pos.at(m.start(1))}")
        for m in TEMPLATE.finditer(region, open_idx):
            q = m.group(1)
            start = m.end()  # first char of template content
            end = string_end(src, start, q)
            if end is None:
                continue  # `${...}` substitution: not a static template
            content = src[start:end]  # raw text, no escape processing
            line, col = (int(x) for x in pos.at(start).split(":"))
            facts.append(f"inline-template - {line}:{col}")
            facts.extend(template_facts(content, Pos(content, line, col), prefix="tpl-"))
    return facts


# ---------------------------------------------------------------- scss


def blank_comments_scss(src):
    out = list(src)
    i, n = 0, len(src)
    while i < n:
        c = src[i]
        if src.startswith("//", i) and (i == 0 or src[i - 1] != ":"):
            while i < n and src[i] != "\n":
                out[i] = " "
                i += 1
        elif src.startswith("/*", i):
            end = src.find("*/", i + 2)
            end = n if end < 0 else end + 2
            for j in range(i, end):
                if out[j] != "\n":
                    out[j] = " "
            i = end
        elif c in "'\"":
            j = i + 1
            while j < n and src[j] != c and src[j] != "\n":
                j += 2 if src[j] == "\\" else 1
            i = j + 1
        else:
            i += 1
    return "".join(out)


def blank_strings(code):
    return re.sub(r"'[^'\n]*'|\"[^\"\n]*\"", lambda m: " " * len(m.group(0)), code)


QUOTED = r"(['\"])([^'\"]+)\2"


def scss_facts(src):
    facts = []
    pos = Pos(src)
    code = blank_comments_scss(src)
    nostr = blank_strings(code)
    for m in re.finditer(r"@(use|forward)\s+" + QUOTED, code):
        facts.append(f"{m.group(1)} {m.group(3)} {pos.at(m.start())}")
    for m in re.finditer(r"@import\s+([^;]+);", code):
        # Quoted targets only; `url(...)` is plain CSS and not a Sass import.
        for t in re.finditer(r"(?:^|,)\s*(['\"])([^'\"]+)\1", m.group(1)):
            facts.append(f"import {t.group(2)} {pos.at(m.start())}")
    for m in re.finditer(r"var\(\s*(--[\w-]+(?:#\{[^}]*\}[\w-]*)*)", nostr):
        facts.append(f"var-use {m.group(1)} {pos.at(m.start(1))}")
    for m in re.finditer(r"^[ \t]*(--[\w-]+(?:#\{[^}]*\}[\w-]*)*)\s*:", nostr, re.M):
        facts.append(f"prop-def {m.group(1)} {pos.at(m.start(1))}")
    for m in re.finditer(r"@(mixin|function)\s+([\w-]+)", nostr):
        facts.append(f"{m.group(1)} {m.group(2)} {pos.at(m.start())}")
    for m in re.finditer(r"@include\s+([\w.-]+)", nostr):
        facts.append(f"include {m.group(1)} {pos.at(m.start())}")
    # Signed values count too; the fact starts at the sign. A '-' that is part
    # of a name (`$gap-1px`, `col-2px`) is not a sign.
    for m in re.finditer(r"(?<![\w$#.-])(-?\d*\.?\d+)px\b", nostr):
        facts.append(f"px {m.group(0)} {pos.at(m.start())}")
    for m in re.finditer(r"@media\s+([^{]+)\{", nostr):
        for feat in ("hover", "prefers-reduced-motion"):
            # `(hover: none)` and the boolean form `(hover)`.
            if re.search(r"\(\s*" + feat + r"\s*[:)]", m.group(1)):
                facts.append(f"media-feature {feat} {pos.at(m.start())}")
    return facts


# ---------------------------------------------------------------- main


def sort_key(line):
    head, lc = line.rsplit(" ", 1)
    kind, name = head.split(" ", 1)
    l, c = (int(x) for x in lc.split(":"))
    return (l, c, kind, name)


def self_test():
    """Edge cases found in review. Run in CI with --self-test."""
    def tpl(s):
        return template_facts(s, Pos(s))

    cases = [
        # Semicolon-less imports, both quote styles, side effects.
        (ts_facts("import 'zone.js'\nimport { A } from \"a\"\n"),
         ["import zone.js 1:1", "import a 2:1"]),
        (ts_facts("import type { T } from './t';\nimport x = require('y');\n"),
         ["import-type ./t 1:1"]),
        # Indented, default, declare, abstract and expression classes.
        (ts_facts("namespace N {\n  export class Inner {}\n}\nexport default class Def {}\n"
                  "declare class Decl {}\nexport abstract class Abs {}\nconst E = class Expr {};\n"),
         ["class Inner 2:16", "class Def 4:22", "class Decl 5:15", "class Abs 6:23", "class Expr 7:17"]),
        # Every decorator, also two on one line; none inside strings/comments.
        (ts_facts("class A { @Input() @HostBinding('x') y = 1; } // @Output()\nconst s = '@Fake()';\n"),
         ["class A 1:7", "decorator Input 1:11", "decorator HostBinding 1:20"]),
        # Quoted inline templates; `template:` outside @Component is ignored.
        (ts_facts("@Component({ template: '<input type=\"checkbox\">' })\nclass C {}\n"
                  "const r = { template: `<b></b>` };\n"),
         ["decorator Component 1:1", "inline-template - 1:25", "tpl-element input 1:25",
          "tpl-attr type 1:32", "tpl-attr-value type=checkbox 1:32", "class C 2:7"]),
        # `${}` in a template literal: not a static template, no facts.
        (ts_facts("@Component({ template: `<p>${x}</p>` })\nclass D {}\n"),
         ["decorator Component 1:1", "class D 2:7"]),
        # Double-quoted templateUrl.
        (ts_facts("@Component({ templateUrl: \"./a.html\" })\nclass E {}\n"),
         ["decorator Component 1:1", "template-url ./a.html 1:27", "class E 2:7"]),
        # <title> is normal content inside <svg>, raw text outside.
        (tpl("<svg><title>@if (a) {<b>x</b>}</title></svg>\n<title>@if (b) {}</title>\n"),
         ["element svg 1:1", "element title 1:6", "block if 1:13", "element b 1:22",
          "element title 2:1"]),
        # An unclosed interpolation ends at the next tag.
        (tpl("{{ open\n<footer class=\"end\"></footer>\n"),
         ["element footer 2:1", "attr class 2:9"]),
        # Static type / role values.
        (tpl("<li role=\"separator\"></li><input type=checkbox [type]=\"t\">"),
         ["element li 1:1", "attr role 1:5", "attr-value role=separator 1:5",
          "element input 1:27", "attr type 1:34", "attr-value type=checkbox 1:34",
          "attr [type] 1:48"]),
        # Double-quoted Sass modules; signed px; `-` inside a name is no sign.
        (scss_facts("@use \"sass:math\";\n@import 'a', \"b\";\n.x { margin: -1px 0; gap: $s-2px; }\n"),
         ["use sass:math 1:1", "import a 2:1", "import b 2:1", "px -1px 3:14"]),
        # Block parameters are skipped: `<` in a condition is not a tag.
        (tpl("@if (a<b) { <span>OK</span> }\n@if (a < b && s === ')') { <i></i> }\n"),
         ["block if 1:1", "element span 1:13", "block if 2:1", "element i 2:28"]),
        # `@let` runs to `;`, even with `<` in the expression.
        (tpl("@let x = a<b;\n<p></p>\n"), ["block let 1:1", "element p 2:1"]),
        # Boolean media feature `(hover)`.
        (scss_facts("@media (hover) { .a { color: red; } }\n"), ["media-feature hover 1:1"]),
    ]
    failed = 0
    for got, want in cases:
        if sorted(got, key=sort_key) != sorted(want, key=sort_key):
            failed += 1
            print(f"self-test failed:\n  want {want}\n  got  {got}")
    if failed:
        sys.exit(1)
    print(f"self-test: {len(cases)} cases ok")


def main():
    if "--self-test" in sys.argv:
        self_test()
        return
    check = "--check" in sys.argv
    stale = []
    files = sorted(p for p in ROOT.rglob("*") if p.is_file() and p.suffix in (".html", ".ts", ".scss"))
    for path in files:
        src = path.read_text(encoding="utf-8")
        if path.suffix == ".html":
            facts = template_facts(src, Pos(src))
        elif path.suffix == ".ts":
            facts = ts_facts(src)
        else:
            facts = scss_facts(src)
        facts = sorted(set(facts), key=sort_key)
        header = ["# Expected facts. Generated by scripts/corpus_facts.py, reviewed by hand."]
        if path.name.startswith("malformed"):
            header.append("expect-error - 0:0")
        body = "\n".join(header + facts) + "\n"
        out = path.with_name(path.name + ".facts")
        if check:
            if not out.exists() or out.read_text(encoding="utf-8") != body:
                stale.append(str(out))
        else:
            out.write_text(body, encoding="utf-8")
    if stale:
        print("stale facts files:\n  " + "\n  ".join(stale))
        sys.exit(1)
    print(f"{len(files)} corpus files")


if __name__ == "__main__":
    main()
