#!/usr/bin/env python3
"""Generate expected-facts files for the synthetic parser corpus.

This is an independent oracle: small hand-written scanners, no parser library.
The output is committed next to each corpus file as `<file>.facts` and is
reviewed by hand. The Rust harness compares each candidate parser against it.

Fact line format:  <kind> <name> <line>:<col>
  line and col are 1-based; col counts Unicode scalar values (chars), not bytes.

Usage:  python3 -I scripts/corpus_facts.py [--check]
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent / "tests" / "corpus"

BLOCK_KEYWORDS = {
    "if", "else", "for", "empty", "switch", "case", "default",
    "defer", "placeholder", "loading", "error", "let",
}


class Pos:
    """Maps a char index in `text` to (line, col), with an optional base."""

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
        line = lo
        col = idx - self.starts[lo]
        if line == 0:
            return f"{self.base_line}:{self.base_col + col}"
        return f"{self.base_line + line}:{col + 1}"


# ---------------------------------------------------------------- templates


def template_facts(src, pos, prefix=""):
    facts = []
    n = len(src)
    i = 0

    def add(kind, name, idx):
        facts.append(f"{prefix}{kind} {name} {pos.at(idx)}")

    def scan_text(i, stop_at_brace=False):
        """Scan text content. Returns index after the stop."""
        depth = 0
        while i < n:
            if src.startswith("<!--", i):
                end = src.find("-->", i + 4)
                i = n if end < 0 else end + 3
            elif src.startswith("</", i):
                end = src.find(">", i)
                i = n if end < 0 else end + 1
            elif src[i] == "<" and i + 1 < n and src[i + 1].isalpha():
                i = scan_tag(i)
            elif src.startswith("{{", i):
                end = src.find("}}", i + 2)
                i = n if end < 0 else end + 2
            elif src[i] == "{":
                m = re.compile(r"\{\s*([A-Za-z_][\w.]*)\s*,\s*(plural|select)\s*,").match(src, i)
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
                m = re.compile(r"@([a-z]+)\b").match(src, i)
                if m and m.group(1) in BLOCK_KEYWORDS:
                    add("block", m.group(1), i)
                    i = m.end()
                else:
                    i += 1
            else:
                i += 1
        return i

    def scan_icu_cases(i):
        while i < n:
            while i < n and src[i].isspace():
                i += 1
            if i >= n:
                return i
            if src[i] == "}":
                return i + 1
            m = re.compile(r"[^\s{}]+").match(src, i)
            if not m:
                return i + 1
            i = m.end()
            while i < n and src[i].isspace():
                i += 1
            if i < n and src[i] == "{":
                i = scan_text(i + 1, stop_at_brace=True)
        return i

    def scan_tag(i):
        start = i
        m = re.compile(r"<([A-Za-z][\w:.-]*)").match(src, i)
        name = m.group(1)
        add("element", name, start)
        i = m.end()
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
                break
            m = re.compile(r"[^\s=>/\"']+").match(src, i)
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
                    m2 = re.compile(r"[^\s>]+").match(src, i)
                    if m2:
                        value = m2.group(0)
                        i = m2.end()
            if (aname == "i18n" or aname.startswith("i18n-")) and value and "@@" in value:
                add("i18n-id", value.split("@@", 1)[1].strip(), astart)
        if name.lower() in ("script", "style", "textarea", "title"):
            end = src.lower().find(f"</{name.lower()}", i)
            i = n if end < 0 else end
        return i

    scan_text(0)
    return facts


# ---------------------------------------------------------------- typescript


def blank_comments_ts(src):
    """Replace // and /* */ comments with spaces, keep strings and templates."""
    out = list(src)
    i, n = 0, len(src)
    while i < n:
        c = src[i]
        if src.startswith("//", i):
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
        elif c in "'\"`":
            j = i + 1
            while j < n and src[j] != c:
                j += 2 if src[j] == "\\" else 1
            i = j + 1
        else:
            i += 1
    return "".join(out)


def ts_facts(src):
    facts = []
    pos = Pos(src)
    code = blank_comments_ts(src)
    for m in re.finditer(r"^import\s+(type\s+)?[^;]*?from\s+'([^']+)'", code, re.M | re.S):
        kind = "import-type" if m.group(1) else "import"
        facts.append(f"{kind} {m.group(2)} {pos.at(m.start())}")
    for m in re.finditer(r"^(?:export\s+)?(?:abstract\s+)?class\s+([A-Za-z_$][\w$]*)", code, re.M):
        facts.append(f"class {m.group(1)} {pos.at(m.start(1))}")
    for m in re.finditer(r"^[ \t]*@([A-Z]\w*)\(", code, re.M):
        idx = m.start() + m.group(0).index("@")
        facts.append(f"decorator {m.group(1)} {pos.at(idx)}")
    for m in re.finditer(r"templateUrl:\s*'([^']+)'", code):
        facts.append(f"template-url {m.group(1)} {pos.at(m.start(1) - 1)}")
    for m in re.finditer(r"template:\s*`", code):
        start = m.end()  # first char of template content
        end = src.find("`", start)
        content = src[start:end]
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


def scss_facts(src):
    facts = []
    pos = Pos(src)
    code = blank_comments_scss(src)
    nostr = blank_strings(code)
    for m in re.finditer(r"@(use|forward)\s+'([^']+)'", code):
        facts.append(f"{m.group(1)} {m.group(2)} {pos.at(m.start())}")
    for m in re.finditer(r"@import\s+([^;]+);", code):
        for t in re.findall(r"^\s*'([^']+)'", m.group(1)) + re.findall(r",\s*'([^']+)'", m.group(1)):
            facts.append(f"import {t} {pos.at(m.start())}")
    for m in re.finditer(r"var\(\s*(--[\w-]+(?:#\{[^}]*\}[\w-]*)*)", nostr):
        facts.append(f"var-use {m.group(1)} {pos.at(m.start(1))}")
    for m in re.finditer(r"^[ \t]*(--[\w-]+(?:#\{[^}]*\}[\w-]*)*)\s*:", nostr, re.M):
        facts.append(f"prop-def {m.group(1)} {pos.at(m.start(1))}")
    for m in re.finditer(r"@(mixin|function)\s+([\w-]+)", nostr):
        facts.append(f"{m.group(1)} {m.group(2)} {pos.at(m.start())}")
    for m in re.finditer(r"@include\s+([\w.-]+)", nostr):
        facts.append(f"include {m.group(1)} {pos.at(m.start())}")
    for m in re.finditer(r"(?<![\w$#.-])(\d*\.?\d+)px\b", nostr):
        facts.append(f"px {m.group(0)} {pos.at(m.start())}")
    for m in re.finditer(r"@media\s+([^{]+)\{", nostr):
        for feat in ("hover", "prefers-reduced-motion"):
            if re.search(r"\(\s*" + feat + r"\s*:", m.group(1)):
                facts.append(f"media-feature {feat} {pos.at(m.start())}")
    return facts


def sort_key(line):
    kind, name, lc = line.rsplit(" ", 2)[0], line.rsplit(" ", 2)[1], line.rsplit(" ", 1)[1]
    l, c = (int(x) for x in lc.split(":"))
    return (l, c, kind, name)


def main():
    check = "--check" in sys.argv
    stale = []
    files = sorted(p for p in ROOT.rglob("*") if p.suffix in (".html", ".ts", ".scss"))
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
