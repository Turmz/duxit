//! SCSS candidates: raffia, biome_css_parser (SCSS mode), tree-sitter-scss-modern.

use super::{Candidate, Fact, Language, LineIndex, Output};

pub fn candidates() -> Vec<Candidate> {
    vec![
        Candidate {
            language: Language::Scss,
            name: "raffia",
            krate: "raffia",
            tree: true,
            parse: raffia_parse_only,
            facts: |_, s| raffia_facts(s),
        },
        Candidate {
            language: Language::Scss,
            name: "biome_css_parser (scss)",
            krate: "biome_css_parser",
            tree: true,
            parse: biome_parse_only,
            facts: |_, s| biome_facts(s),
        },
        Candidate {
            language: Language::Scss,
            name: "tree-sitter-scss-modern",
            krate: "tree-sitter-scss-modern",
            tree: true,
            parse: ts_parse_only,
            facts: |_, s| ts_facts(s),
        },
    ]
}

struct Facts<'s> {
    src: &'s str,
    index: LineIndex<'s>,
    facts: Vec<Fact>,
}

impl<'s> Facts<'s> {
    fn new(src: &'s str) -> Self {
        Self {
            src,
            index: LineIndex::new(src),
            facts: Vec::new(),
        }
    }

    fn add(&mut self, kind: &str, name: &str, offset: usize) {
        let lc = self.index.line_col(offset);
        self.facts.push(Fact::new(kind, name, lc));
    }

    /// `var(<first arg>, ...)`: record the first argument as written.
    fn var_use(&mut self, args_start: usize, args_end: usize) {
        let text = &self.src[args_start..args_end];
        let trimmed = text.trim_start_matches(|c: char| c == '(' || c.is_whitespace());
        let start = args_start + (text.len() - trimmed.len());
        // Stop at a top-level ',' or ')' or whitespace; `#{...}` may hold any of them.
        let mut depth = 0usize;
        let mut prev = ' ';
        let len = trimmed
            .char_indices()
            .find(|&(_, c)| {
                let stop = depth == 0 && (c == ',' || c == ')' || c.is_whitespace());
                match c {
                    '{' if prev == '#' => depth += 1,
                    '}' if depth > 0 => depth -= 1,
                    _ => {}
                }
                prev = c;
                stop
            })
            .map_or(trimmed.len(), |(i, _)| i);
        let name = &trimmed[..len];
        if name.starts_with("--") {
            self.add("var-use", name, start);
        }
    }

    /// A `px` dimension. A `-` right before the number is its sign (the fact
    /// starts at the sign), unless it is part of a name (`$s-2px`), as in
    /// the oracle.
    fn px(&mut self, text: &str, offset: usize) {
        let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
        if !text.ends_with("px") || !digits.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
            return;
        }
        let name_char = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$' | '#' | '.' | '-');
        let before = self.src[..offset].chars().next_back();
        let (start, name) = if text.len() == digits.len() && before == Some('-') {
            let sign_at = offset - 1;
            if self.src[..sign_at]
                .chars()
                .next_back()
                .is_some_and(name_char)
            {
                return; // `-` belongs to a name
            }
            (sign_at, format!("-{text}"))
        } else {
            if before.is_some_and(name_char) {
                return;
            }
            (offset, text.to_string())
        };
        self.add("px", &name, start);
    }

    fn prop_def(&mut self, decl_text: &str, offset: usize) {
        let name = decl_text.split(':').next().unwrap_or_default().trim();
        if name.starts_with("--") {
            self.add("prop-def", name, offset);
        }
    }
}

fn unquote(s: &str) -> &str {
    s.trim().trim_matches(['"', '\''])
}

// ------------------------------------------------------------ raffia

/// Parse with raffia. Returns the tree (if any) and whether raffia reported
/// errors, including the ones it recovered from.
fn raffia_parse(src: &str) -> (Option<raffia::ast::Stylesheet<'_>>, bool) {
    let mut parser = raffia::Parser::new(src, raffia::Syntax::Scss);
    let result = parser.parse::<raffia::ast::Stylesheet>();
    let recovered = !parser.recoverable_errors().is_empty();
    match result {
        Ok(ast) => (Some(ast), recovered),
        Err(_) => (None, true),
    }
}

fn raffia_parse_only(src: &str) -> bool {
    matches!(raffia_parse(src), (Some(_), false))
}

fn raffia_facts(src: &str) -> Output {
    let (Some(ast), error) = raffia_parse(src) else {
        return Output {
            error: true,
            failed: true,
            ..Output::default()
        };
    };
    // raffia has no visitor; walk its serde form, which keeps every span.
    let json = serde_json::to_value(&ast).expect("serialize raffia AST");
    let mut f = Facts::new(src);
    raffia_walk(&json, None, false, &mut f);
    Output {
        facts: f.facts,
        error,
        failed: false,
        templates: Vec::new(),
    }
}

fn span(v: &serde_json::Value) -> Option<(usize, usize)> {
    let s = v.get("span")?;
    Some((
        s.get("start")?.as_u64()? as usize,
        s.get("end")?.as_u64()? as usize,
    ))
}

fn strings(v: &serde_json::Value, out: &mut Vec<String>) {
    match v {
        serde_json::Value::Object(m) => {
            let ty = m.get("type").and_then(|t| t.as_str());
            // `url('...')` is a plain CSS import, not a Sass module.
            if ty == Some("Url") {
                return;
            }
            if ty == Some("Str") {
                if let Some(s) = m.get("value").and_then(|s| s.as_str()) {
                    out.push(s.to_string());
                }
                return;
            }
            m.values().for_each(|x| strings(x, out));
        }
        serde_json::Value::Array(a) => a.iter().for_each(|x| strings(x, out)),
        _ => {}
    }
}

/// `in_prelude`: inside an at-rule's prelude (e.g. `@container style(--x: 1)`),
/// where a declaration is a query, not a definition.
fn raffia_walk(v: &serde_json::Value, media_at: Option<usize>, in_prelude: bool, f: &mut Facts) {
    let mut media_at = media_at;
    match v {
        serde_json::Value::Array(a) => {
            a.iter()
                .for_each(|x| raffia_walk(x, media_at, in_prelude, f));
            return;
        }
        serde_json::Value::Object(_) => {}
        _ => return,
    }
    let ty = v.get("type").and_then(|t| t.as_str()).unwrap_or_default();
    let text = |x: &serde_json::Value| span(x).map(|(s, e)| &f.src[s..e]);
    match ty {
        "AtRule" => {
            let at = span(v).map_or(0, |s| s.0);
            let name = v
                .pointer("/name/name")
                .and_then(|n| n.as_str())
                .unwrap_or_default();
            let prelude = v.get("prelude").cloned().unwrap_or_default();
            match name {
                "use" | "forward" | "import" => {
                    // `@use`/`@forward`: only the `path` field (not `with (...)`
                    // strings). `@import`: every quoted target in the prelude.
                    let mut targets = Vec::new();
                    if name == "import" {
                        strings(&prelude, &mut targets);
                    } else if let Some(path) = prelude.get("path") {
                        strings(path, &mut targets);
                    }
                    for t in targets {
                        f.add(name, &t, at);
                    }
                }
                "mixin" | "function" => {
                    if let Some(n) = prelude.get("name").and_then(text) {
                        let n = n.to_string();
                        f.add(name, &n, at);
                    }
                }
                "include" => {
                    if let Some(n) = prelude.get("name").and_then(text) {
                        let n = n.to_string();
                        f.add("include", &n, at);
                    }
                }
                // A feature counts only when its nearest at-rule is @media.
                "media" => media_at = Some(at),
                _ => media_at = None,
            }
        }
        "MediaFeaturePlain" | "MediaFeatureBoolean" => {
            if let (Some(at), Some(n)) =
                (media_at, v.pointer("/name/name").and_then(|n| n.as_str()))
                && (n == "hover" || n == "prefers-reduced-motion")
            {
                f.add("media-feature", n, at);
            }
        }
        "Declaration" if !in_prelude => {
            if let Some((s, _)) = v.get("name").and_then(span) {
                let (ds, de) = span(v).unwrap_or((s, s));
                let t = f.src[ds..de].to_string();
                f.prop_def(&t, s);
            }
        }
        "Function" => {
            let fname = v.pointer("/name/name").and_then(|n| n.as_str());
            if fname == Some("var")
                && let (Some((_, name_end)), Some((_, end))) =
                    (v.get("name").and_then(span), span(v))
            {
                f.var_use(name_end, end);
            }
        }
        "Dimension" => {
            if let Some((s, e)) = span(v) {
                let t = f.src[s..e].to_string();
                f.px(&t, s);
            }
        }
        _ => {}
    }
    if let serde_json::Value::Object(m) = v {
        for (k, x) in m {
            if k != "span" {
                let in_prelude = in_prelude || (ty == "AtRule" && k == "prelude");
                raffia_walk(x, media_at, in_prelude, f);
            }
        }
    }
}

// ------------------------------------------------------------ biome

fn biome_parse(src: &str) -> biome_css_parser::CssParse {
    biome_css_parser::parse_css(
        src,
        biome_languages::CssFileSource::scss(),
        Default::default(),
    )
}

fn biome_parse_only(src: &str) -> bool {
    !biome_parse(src).has_errors()
}

fn biome_facts(src: &str) -> Output {
    use biome_css_syntax::CssSyntaxKind as K;
    let parse = biome_parse(src);
    let root = parse.syntax();
    let mut f = Facts::new(src);
    let start = |n: &biome_css_syntax::CssSyntaxNode| usize::from(n.text_trimmed_range().start());
    let end = |n: &biome_css_syntax::CssSyntaxNode| usize::from(n.text_trimmed_range().end());
    let at_rule_start = |n: &biome_css_syntax::CssSyntaxNode| {
        n.ancestors()
            .find(|a| a.kind() == K::CSS_AT_RULE)
            .map_or(start(n), |a| start(&a))
    };
    for node in root.descendants() {
        match node.kind() {
            K::SCSS_USE_AT_RULE | K::SCSS_FORWARD_AT_RULE | K::SCSS_IMPORT_AT_RULE => {
                let kind = match node.kind() {
                    K::SCSS_USE_AT_RULE => "use",
                    K::SCSS_FORWARD_AT_RULE => "forward",
                    _ => "import",
                };
                let at = at_rule_start(&node);
                let strs: Vec<String> = node
                    .descendants()
                    .filter(|d| d.kind() == K::CSS_STRING)
                    .filter(|d| d.ancestors().all(|a| a.kind() != K::CSS_URL_FUNCTION))
                    .map(|d| unquote(&d.text_trimmed().to_string()).to_string())
                    .collect();
                let strs = if kind == "import" {
                    strs
                } else {
                    strs.into_iter().take(1).collect()
                };
                for s in strs {
                    f.add(kind, &s, at);
                }
            }
            K::SCSS_MIXIN_AT_RULE | K::SCSS_FUNCTION_AT_RULE | K::SCSS_INCLUDE_AT_RULE => {
                let kind = match node.kind() {
                    K::SCSS_MIXIN_AT_RULE => "mixin",
                    K::SCSS_FUNCTION_AT_RULE => "function",
                    _ => "include",
                };
                // The name is the first child node after the keyword token.
                if let Some(name) = node.children().next() {
                    let n = name.text_trimmed().to_string();
                    f.add(kind, &n, at_rule_start(&node));
                }
            }
            K::CSS_QUERY_FEATURE_PLAIN | K::CSS_QUERY_FEATURE_BOOLEAN => {
                // Only when the nearest at-rule is @media (not @container etc.).
                let nearest = node.ancestors().find(|a| a.kind() == K::CSS_AT_RULE);
                let is_media = nearest
                    .as_ref()
                    .is_some_and(|a| a.children().any(|c| c.kind() == K::CSS_MEDIA_AT_RULE));
                let name = node.children().next().map(|c| c.text_trimmed().to_string());
                if is_media
                    && let Some(n) = name.filter(|n| n == "hover" || n == "prefers-reduced-motion")
                {
                    f.add("media-feature", &n, at_rule_start(&node));
                }
            }
            // A declaration inside a query (`@container style(--x: 1)`) is
            // a test, not a definition.
            K::CSS_GENERIC_PROPERTY
                if !node
                    .ancestors()
                    .any(|a| format!("{:?}", a.kind()).contains("QUERY")) =>
            {
                let t = node.text_trimmed().to_string();
                f.prop_def(&t, start(&node));
            }
            K::CSS_FUNCTION => {
                let mut kids = node.children();
                if let Some(name) = kids.next()
                    && name.text_trimmed() == "var"
                {
                    f.var_use(end(&name), end(&node));
                }
            }
            K::CSS_REGULAR_DIMENSION => {
                let t = node.text_trimmed().to_string();
                f.px(&t, start(&node));
            }
            _ => {}
        }
    }
    Output {
        facts: f.facts,
        error: parse.has_errors(),
        failed: false,
        templates: Vec::new(),
    }
}

// ------------------------------------------------------------ tree-sitter

fn ts_parse(src: &str) -> Option<tree_sitter::Tree> {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_scss_modern::LANGUAGE.into())
        .ok()?;
    parser.parse(src, None)
}

fn ts_parse_only(src: &str) -> bool {
    ts_parse(src).is_some_and(|t| !t.root_node().has_error())
}

fn ts_facts(src: &str) -> Output {
    let Some(tree) = ts_parse(src) else {
        return Output {
            error: true,
            failed: true,
            ..Output::default()
        };
    };
    let mut f = Facts::new(src);
    let root = tree.root_node();
    let mut cursor = root.walk();
    let mut stack = vec![(root, None::<usize>)];
    while let Some((node, media_at)) = stack.pop() {
        let mut media_at = media_at;
        let text = &src[node.byte_range()];
        let first_named = |kind: &str| {
            let mut c = node.walk();
            node.named_children(&mut c).find(|n| n.kind() == kind)
        };
        match node.kind() {
            "use_statement" | "forward_statement" | "import_statement" => {
                let kind = node.kind().trim_end_matches("_statement");
                let mut c = node.walk();
                let strs: Vec<String> = node
                    .named_children(&mut c)
                    .filter(|n| n.kind() == "string_value")
                    .map(|n| unquote(&src[n.byte_range()]).to_string())
                    .collect();
                let strs = if kind == "import" {
                    strs
                } else {
                    strs.into_iter().take(1).collect()
                };
                for s in strs {
                    f.add(kind, &s, node.start_byte());
                }
            }
            "mixin_statement" | "function_statement" | "include_statement" => {
                let kind = node.kind().trim_end_matches("_statement");
                let name = first_named("identifier").or_else(|| first_named("function_name"));
                if let Some(n) = name {
                    f.add(kind, &src[n.byte_range()], node.start_byte());
                }
            }
            // A feature counts only when its nearest at-rule is @media.
            "media_statement" => media_at = Some(node.start_byte()),
            k if k.ends_with("_statement") => media_at = None,
            // `(hover: none)` is a feature_query; boolean `(hover)` is a
            // keyword_query in a parenthesized_query.
            "feature_query" | "parenthesized_query" => {
                let name = first_named("feature_name").or_else(|| first_named("keyword_query"));
                if let (Some(at), Some(n)) = (media_at, name) {
                    let n = &src[n.byte_range()];
                    if n == "hover" || n == "prefers-reduced-motion" {
                        f.add("media-feature", n, at);
                    }
                }
            }
            "declaration" => f.prop_def(text, node.start_byte()),
            "call_expression" => {
                if let (Some(name), Some(args)) =
                    (first_named("function_name"), first_named("arguments"))
                    && &src[name.byte_range()] == "var"
                {
                    f.var_use(args.start_byte(), args.end_byte());
                }
            }
            "integer_value" | "float_value" => f.px(text, node.start_byte()),
            _ => {}
        }
        let children: Vec<_> = node.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev().map(|c| (c, media_at)));
    }
    Output {
        facts: f.facts,
        error: root.has_error(),
        failed: false,
        templates: Vec::new(),
    }
}
