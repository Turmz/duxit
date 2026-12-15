//! TypeScript candidates: oxc_parser and swc_ecma_parser.

use super::{Candidate, Fact, Language, LineIndex, Output};
use std::path::Path;

pub fn candidates() -> Vec<Candidate> {
    vec![
        Candidate {
            language: Language::TypeScript,
            name: "oxc_parser",
            krate: "oxc_parser",
            tree: true,
            parse: oxc_parse_only,
            facts: oxc_facts,
        },
        Candidate {
            language: Language::TypeScript,
            name: "swc_ecma_parser",
            krate: "swc_ecma_parser",
            tree: true,
            parse: swc_parse_only,
            facts: swc_facts,
        },
    ]
}

/// TS fact kinds (the `tpl-*` kinds belong to the template evaluation).
pub const TS_KINDS: &[&str] = &[
    "import",
    "import-type",
    "class",
    "decorator",
    "template-url",
    "inline-template",
];

// ------------------------------------------------------------------ oxc

mod oxc {
    pub use oxc_allocator::Allocator;
    pub use oxc_ast::ast::*;
    pub use oxc_ast_visit::{Visit, walk};
    pub use oxc_parser::Parser;
    pub use oxc_span::SourceType;
}

fn oxc_parse_only(src: &str) -> bool {
    let alloc = oxc::Allocator::default();
    let ret = oxc::Parser::new(&alloc, src, oxc::SourceType::ts()).parse();
    !ret.diagnostics.has_errors()
}

/// An inline `template:` string found in a component decorator.
#[derive(Debug, Clone)]
pub struct InlineTemplate {
    /// Byte offset of the first char after the opening quote or backtick.
    pub start: usize,
    /// Raw template text (escapes not processed, so offsets stay exact).
    pub text: String,
}

struct OxcFacts<'s> {
    src: &'s str,
    index: LineIndex<'s>,
    facts: Vec<Fact>,
    templates: Vec<InlineTemplate>,
}

impl<'s> OxcFacts<'s> {
    fn add(&mut self, kind: &str, name: &str, offset: u32) {
        let lc = self.index.line_col(offset as usize);
        self.facts.push(Fact::new(kind, name, lc));
    }

    fn template(&mut self, start: usize, end: usize) {
        self.add("inline-template", "-", start as u32);
        self.templates.push(InlineTemplate {
            start,
            text: self.src[start..end].to_string(),
        });
    }
}

impl<'a> oxc::Visit<'a> for OxcFacts<'_> {
    fn visit_import_declaration(&mut self, it: &oxc::ImportDeclaration<'a>) {
        let kind = if it.import_kind.is_type() {
            "import-type"
        } else {
            "import"
        };
        self.add(
            kind,
            it.source.value.as_str().unwrap_or_default(),
            it.span.start,
        );
    }

    fn visit_class(&mut self, it: &oxc::Class<'a>) {
        if let Some(id) = &it.id {
            self.add("class", id.name.as_str(), id.span.start);
        }
        oxc::walk::walk_class(self, it);
    }

    fn visit_decorator(&mut self, it: &oxc::Decorator<'a>) {
        let oxc::Expression::CallExpression(call) = &it.expression else {
            return;
        };
        let oxc::Expression::Identifier(callee) = &call.callee else {
            return;
        };
        self.add("decorator", callee.name.as_str(), it.span.start);
        if callee.name != "Component" {
            return;
        }
        let Some(oxc::Argument::ObjectExpression(obj)) = call.arguments.first() else {
            return;
        };
        for prop in &obj.properties {
            let oxc::ObjectPropertyKind::ObjectProperty(p) = prop else {
                continue;
            };
            let oxc::PropertyKey::StaticIdentifier(key) = &p.key else {
                continue;
            };
            match (key.name.as_str(), &p.value) {
                ("templateUrl", oxc::Expression::StringLiteral(s)) => {
                    self.add(
                        "template-url",
                        s.value.as_str().unwrap_or_default(),
                        s.span.start,
                    );
                }
                // A backtick string with no `${}`, or a quoted string. The span
                // includes the delimiters; content starts after the first one.
                ("template", oxc::Expression::TemplateLiteral(t)) if t.quasis.len() == 1 => {
                    self.template(t.span.start as usize + 1, t.span.end as usize - 1);
                }
                ("template", oxc::Expression::StringLiteral(s)) => {
                    self.template(s.span.start as usize + 1, s.span.end as usize - 1);
                }
                _ => {}
            }
        }
    }
}

fn oxc_facts(_: &Path, src: &str) -> Output {
    let alloc = oxc::Allocator::default();
    let ret = oxc::Parser::new(&alloc, src, oxc::SourceType::ts()).parse();
    let mut v = OxcFacts {
        src,
        index: LineIndex::new(src),
        facts: vec![],
        templates: vec![],
    };
    oxc::Visit::visit_program(&mut v, &ret.program);
    Output {
        facts: v.facts,
        error: ret.diagnostics.has_errors(),
        failed: ret.fatal_error,
        templates: Vec::new(),
    }
}

/// Find inline templates with oxc. Used by the template evaluation to test
/// mapping from template positions back to the `.ts` file.
pub fn inline_templates(src: &str) -> Vec<InlineTemplate> {
    let alloc = oxc::Allocator::default();
    let ret = oxc::Parser::new(&alloc, src, oxc::SourceType::ts()).parse();
    let mut v = OxcFacts {
        src,
        index: LineIndex::new(src),
        facts: vec![],
        templates: vec![],
    };
    oxc::Visit::visit_program(&mut v, &ret.program);
    v.templates
}

// ------------------------------------------------------------------ swc

mod swc {
    pub use swc_common::{BytePos, input::StringInput};
    pub use swc_ecma_ast::*;
    pub use swc_ecma_parser::{Parser, Syntax, TsSyntax, lexer::Lexer};
    pub use swc_ecma_visit::{Visit, VisitWith};
}

fn swc_parse(src: &str) -> (Option<swc::Module>, bool) {
    // swc reserves BytePos(0) as "dummy", so files start at 1.
    let input = swc::StringInput::new(src, swc::BytePos(1), swc::BytePos(1 + src.len() as u32));
    let syntax = swc::Syntax::Typescript(swc::TsSyntax {
        decorators: true,
        ..Default::default()
    });
    let lexer = swc::Lexer::new(syntax, swc::EsVersion::EsNext, input, None);
    let mut parser = swc::Parser::new_from(lexer);
    let module = parser.parse_module();
    let recovered = !parser.take_errors().is_empty();
    match module {
        Ok(m) => (Some(m), recovered),
        Err(_) => (None, true),
    }
}

fn swc_parse_only(src: &str) -> bool {
    let (m, err) = swc_parse(src);
    m.is_some() && !err
}

struct SwcFacts<'s> {
    index: LineIndex<'s>,
    facts: Vec<Fact>,
}

impl SwcFacts<'_> {
    fn add(&mut self, kind: &str, name: &str, pos: swc::BytePos) {
        let lc = self.index.line_col(pos.0 as usize - 1);
        self.facts.push(Fact::new(kind, name, lc));
    }
}

impl swc::Visit for SwcFacts<'_> {
    fn visit_import_decl(&mut self, it: &swc::ImportDecl) {
        let kind = if it.type_only {
            "import-type"
        } else {
            "import"
        };
        self.add(kind, &it.src.value.to_string_lossy(), it.span.lo);
    }

    fn visit_class_decl(&mut self, it: &swc::ClassDecl) {
        self.add("class", &it.ident.sym, it.ident.span.lo);
        swc::VisitWith::visit_children_with(it, self);
    }

    /// `export default class X {}` and `const E = class X {}`.
    fn visit_class_expr(&mut self, it: &swc::ClassExpr) {
        if let Some(id) = &it.ident {
            self.add("class", &id.sym, id.span.lo);
        }
        swc::VisitWith::visit_children_with(it, self);
    }

    fn visit_decorator(&mut self, it: &swc::Decorator) {
        let swc::Expr::Call(call) = &*it.expr else {
            return;
        };
        let swc::Callee::Expr(callee) = &call.callee else {
            return;
        };
        let swc::Expr::Ident(callee) = &**callee else {
            return;
        };
        self.add("decorator", &callee.sym, it.span.lo);
        if &*callee.sym != "Component" {
            return;
        }
        let Some(arg) = call.args.first() else { return };
        let swc::Expr::Object(obj) = &*arg.expr else {
            return;
        };
        for prop in &obj.props {
            let swc::PropOrSpread::Prop(p) = prop else {
                continue;
            };
            let swc::Prop::KeyValue(kv) = &**p else {
                continue;
            };
            let swc::PropName::Ident(key) = &kv.key else {
                continue;
            };
            match (&*key.sym, &*kv.value) {
                ("templateUrl", swc::Expr::Lit(swc::Lit::Str(s))) => {
                    self.add("template-url", &s.value.to_string_lossy(), s.span.lo);
                }
                ("template", swc::Expr::Tpl(t)) if t.quasis.len() == 1 => {
                    self.add("inline-template", "-", t.span.lo + swc::BytePos(1));
                }
                ("template", swc::Expr::Lit(swc::Lit::Str(s))) => {
                    self.add("inline-template", "-", s.span.lo + swc::BytePos(1));
                }
                _ => {}
            }
        }
    }
}

fn swc_facts(_: &Path, src: &str) -> Output {
    let (module, error) = swc_parse(src);
    let Some(module) = module else {
        return Output {
            error: true,
            failed: true,
            ..Output::default()
        };
    };
    let mut v = SwcFacts {
        index: LineIndex::new(src),
        facts: vec![],
    };
    swc::VisitWith::visit_with(&module, &mut v);
    Output {
        facts: v.facts,
        error,
        failed: false,
        templates: Vec::new(),
    }
}
