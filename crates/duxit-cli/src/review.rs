//! Review prompts require rendered evidence and never count as diagnostics.
use duxit_core::engine::Project;

pub fn guidance(project: &Project, rel: &str) -> &'static str {
    // Script globs also cover inline templates, but most scripts have no UI.
    if matches!(
        rel.rsplit_once('.').map(|(_, ext)| ext),
        Some("html" | "jsx" | "tsx" | "vue" | "svelte" | "css" | "scss")
    ) && project.config.plugins.iter().any(|p| p == "@duxit/unslop")
        && !project.ignore.is_match(rel)
        && project
            .rules
            .iter()
            .any(|r| r.rule.id.starts_with("unslop/") && r.applies_to(rel))
    {
        include_str!("../../../docs/unslop-review.md")
    } else {
        ""
    }
}
