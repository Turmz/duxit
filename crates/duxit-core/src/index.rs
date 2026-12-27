//! The cross-file index: facts that one file's check needs from other
//! files. SCSS custom properties and imports (with `@use` / `@forward` /
//! `@import` resolution), XLF message ids, and which component uses a
//! template (`templateUrl`).
//!
//! Facts are cached per file in `.duxit/cache/index.json`, keyed by the
//! file's size and modification time, so checking one file in a big
//! repository reads only what changed.

use crate::checks::properties::{self, Property};
use crate::engine::parse_file;
use duxit_parsers::{PARSER_CRASHED, scss};
use serde::{Deserialize, Serialize};
use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};

/// The cache file, relative to the project root.
pub const CACHE_FILE: &str = ".duxit/cache/index.json";
/// Raise this when the parsers extract other facts from the same file.
const CACHE_VERSION: u32 = 8;

/// One `@use`, `@forward` or `@import`: the kind decides which file Sass
/// loads (`@import` prefers `x.import.scss`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SassImport {
    /// `use`, `forward` or `import`.
    pub kind: String,
    pub url: String,
}

impl From<&scss::Import> for SassImport {
    fn from(i: &scss::Import) -> Self {
        Self {
            kind: i.kind.to_string(),
            url: i.url.clone(),
        }
    }
}

/// What the index keeps of one file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Facts {
    /// SCSS/CSS: custom properties defined (`--x: ...`).
    pub defines: Vec<String>,
    /// SCSS/CSS: `@use`, `@forward` and `@import` rules.
    pub imports: Vec<SassImport>,
    /// Custom properties read, and set outside a stylesheet. A name built at
    /// runtime ends in `*`.
    pub reads: Vec<String>,
    pub sets: Vec<String>,
    /// XLF: message ids.
    pub ids: Vec<String>,
    /// External templates whose owning component handles keyboard events.
    pub keyboard_templates: Vec<String>,
    /// The parser crashed, so the facts above are not complete.
    pub crashed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    len: u64,
    modified: u128,
    facts: Facts,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Cache {
    version: u32,
    entries: BTreeMap<String, Entry>,
}

/// A fixed set of committed paths and contents. The index handles ignored
/// generated inputs separately from this tree.
pub trait Snapshot: std::fmt::Debug {
    fn paths(&self) -> &BTreeSet<PathBuf>;
    fn read(&self, path: &Path) -> crate::Result<Vec<u8>>;
}

/// The index of one project. Facts are read on demand.
#[derive(Debug)]
pub struct Index {
    snapshot: Option<Box<dyn Snapshot>>,
    read_error: RefCell<Option<crate::Error>>,
    snapshot_facts: RefCell<HashMap<PathBuf, Facts>>,
    snapshot_scripts: OnceCell<HashMap<PathBuf, Vec<PathBuf>>>,
    root: PathBuf,
    load_paths: Vec<PathBuf>,
    /// tsconfig `paths`: (alias, targets), from `tsconfig.base.json` or `tsconfig.json`.
    ts_paths: Vec<(String, Vec<PathBuf>)>,
    cache: RefCell<Cache>,
    dirty: RefCell<bool>,
    globbed: RefCell<HashMap<String, Vec<PathBuf>>>,
    generated: RefCell<Option<BTreeSet<PathBuf>>>,
    tracked: OnceCell<BTreeSet<PathBuf>>,
    test_files: RefCell<HashMap<String, BTreeMap<String, Vec<String>>>>,
}

/// TS source that reads key events: `keydown`/`keyup` listeners or arrow keys.
///
/// shortcut: a text search, not a parse; a comment that says "keydown"
/// counts. Use the TS AST if that gives wrong passes.
pub fn handles_keys(src: &str) -> bool {
    ["keydown", "keyup", "ArrowDown", "ArrowUp"]
        .iter()
        .any(|k| src.contains(k))
}

/// The ids of `<trans-unit id>` (XLIFF 1.2) and `<unit id>` (XLIFF 2)
/// elements. Comments and CDATA sections are skipped.
///
/// shortcut: a small scanner, not an XML parser; ids with entities
/// (`&amp;`) are kept as written. Use an XML parser if real files need it.
pub fn xlf_ids(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = src;
    while let Some(lt) = rest.find('<') {
        rest = &rest[lt..];
        let skip_to = |end: &str| rest.find(end).map_or(rest.len(), |p| p + end.len());
        if rest.starts_with("<!--") {
            rest = &rest[skip_to("-->")..];
            continue;
        }
        if rest.starts_with("<![CDATA[") {
            rest = &rest[skip_to("]]>")..];
            continue;
        }
        let name_end = rest[1..]
            .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
            .map_or(rest.len(), |p| p + 1);
        let name = &rest[1..name_end];
        let tag_end = tag_end(rest);
        if (name == "trans-unit" || name == "unit")
            && let Some(id) = attribute(&rest[name_end..tag_end], "id")
        {
            out.push(id.to_string());
        }
        rest = &rest[tag_end.max(1)..];
    }
    out
}

/// The end of the tag that starts `text` (after `>`), skipping quoted values.
fn tag_end(text: &str) -> usize {
    let mut quote = None;
    for (i, c) in text.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => return i + 1,
            _ => {}
        }
    }
    text.len()
}

/// The value of attribute `name` in a tag's attribute text
/// (`id = "x"`, `id='x'`).
fn attribute<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = attrs;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/' || c == '>');
        let n_end = rest.find(|c: char| c.is_whitespace() || c == '=')?;
        let (n, after) = rest.split_at(n_end);
        let after = after.trim_start().strip_prefix('=')?.trim_start();
        let q = after.chars().next().filter(|c| *c == '"' || *c == '\'')?;
        let v_end = after[1..].find(q)? + 1;
        if n == name {
            return Some(&after[1..v_end]);
        }
        rest = &after[v_end + 1..];
    }
}

impl Index {
    /// An index for the project at `root`. `load_paths` are extra SCSS load
    /// paths, relative to the root. A missing or old cache is ignored.
    pub fn new(root: &Path, load_paths: &[String]) -> Self {
        let cache = std::fs::read(root.join(CACHE_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice::<Cache>(&b).ok())
            .filter(|c| c.version == CACHE_VERSION)
            .unwrap_or(Cache {
                version: CACHE_VERSION,
                entries: BTreeMap::new(),
            });
        Self {
            snapshot: None,
            read_error: RefCell::default(),
            snapshot_facts: RefCell::default(),
            snapshot_scripts: OnceCell::new(),
            root: root.to_path_buf(),
            load_paths: load_paths.iter().map(|p| root.join(p)).collect(),
            ts_paths: ts_paths(root, |p| std::fs::read_to_string(p).ok()),
            cache: RefCell::new(cache),
            dirty: RefCell::new(false),
            tracked: OnceCell::new(),
            test_files: RefCell::default(),
            generated: RefCell::default(),
            globbed: RefCell::new(HashMap::new()),
        }
    }

    /// Snapshot facts live only for this check, independent of the disk cache.
    pub fn from_snapshot(root: &Path, load_paths: &[String], snapshot: Box<dyn Snapshot>) -> Self {
        let mut index = Self {
            snapshot: Some(snapshot),
            read_error: RefCell::default(),
            snapshot_facts: RefCell::default(),
            snapshot_scripts: OnceCell::new(),
            root: root.to_path_buf(),
            load_paths: load_paths.iter().map(|p| root.join(p)).collect(),
            ts_paths: Vec::new(),
            cache: RefCell::default(),
            dirty: RefCell::default(),
            tracked: OnceCell::new(),
            test_files: RefCell::default(),
            generated: RefCell::default(),
            globbed: RefCell::default(),
        };
        index.ts_paths = ts_paths(root, |path| index.read_snapshot(path));
        index
    }

    fn is_generated(&self, path: &Path) -> bool {
        self.generated
            .borrow()
            .as_ref()
            .is_some_and(|paths| paths.contains(path))
    }

    fn is_file(&self, path: &Path) -> bool {
        self.snapshot.as_ref().map_or_else(
            || path.is_file(),
            |tree| tree.paths().contains(path) || self.is_generated(path),
        )
    }

    fn read_snapshot(&self, path: &Path) -> Option<String> {
        let tree = self.snapshot.as_ref()?;
        if !tree.paths().contains(path) {
            if !self.is_generated(path) {
                return None;
            }
            return std::fs::read_to_string(path)
                .map_err(|e| {
                    self.read_error
                        .borrow_mut()
                        .get_or_insert(crate::Error::new(format!("{}: {e}", path.display())));
                })
                .ok();
        }
        match tree.read(path) {
            Ok(bytes) => String::from_utf8(bytes).ok(),
            Err(err) => {
                self.read_error.borrow_mut().get_or_insert(err);
                None
            }
        }
    }

    // Rules use optional facts. A missing blob in a known tree is an error,
    // even if the rule would have treated the missing dependency as optional.
    pub(crate) fn check_reads(&self) -> crate::Result<()> {
        self.read_error.borrow_mut().take().map_or(Ok(()), Err)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Write the cache if it changed. Errors are ignored: the cache only
    /// saves time.
    pub fn save(&self) {
        if !*self.dirty.borrow() {
            return;
        }
        let mut cache = self.cache.borrow_mut();
        cache.entries.retain(|rel, _| self.root.join(rel).is_file());
        let path = self.root.join(CACHE_FILE);
        if let Some(dir) = path.parent()
            && std::fs::create_dir_all(dir).is_ok()
            && let Ok(json) = serde_json::to_vec(&*cache)
        {
            // The folder ignores itself, so git never shows the cache.
            let ignore = dir.join(".gitignore");
            if !ignore.exists() {
                let _ = std::fs::write(ignore, "*\n");
            }
            if std::fs::write(path, json).is_ok() {
                // Written: the next check must not write it again.
                *self.dirty.borrow_mut() = false;
            }
        }
    }

    fn rel(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    }

    /// The facts of a file, from the cache when its size and time match.
    /// `None` if it cannot be read.
    pub fn facts(&self, path: &Path) -> Option<Facts> {
        if self.snapshot.is_some() {
            if !self.is_file(path) {
                return None;
            }
            if let Some(facts) = self.snapshot_facts.borrow().get(path) {
                return Some(facts.clone());
            }
            let facts = facts_of(path, &self.read_snapshot(path)?);
            self.snapshot_facts
                .borrow_mut()
                .insert(path.to_path_buf(), facts.clone());
            return Some(facts);
        }
        let meta = std::fs::metadata(path).ok()?;
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());
        let rel = self.rel(path);
        if let Some(e) = self.cache.borrow().entries.get(&rel)
            && e.len == meta.len()
            && e.modified == modified
        {
            return Some(e.facts.clone());
        }
        let src = String::from_utf8(std::fs::read(path).ok()?).ok()?;
        let facts = facts_of(path, &src);
        self.cache.borrow_mut().entries.insert(
            rel,
            Entry {
                len: meta.len(),
                modified,
                facts: facts.clone(),
            },
        );
        *self.dirty.borrow_mut() = true;
        Some(facts)
    }

    /// A later ignore rule does not untrack an existing test. Supplement the
    /// disk walk from Git's index once per project, without reading file bodies.
    /// Outside a Git worktree the disk walk alone determines eligibility.
    fn tracked_paths(&self) -> &BTreeSet<PathBuf> {
        self.tracked.get_or_init(|| {
            let Ok(output) = crate::git_command(&self.root)
                .args(["ls-files", "--cached", "-z", "--", "."])
                .output()
            else {
                return BTreeSet::new();
            };
            if !output.status.success() {
                return BTreeSet::new();
            }
            output
                .stdout
                .split(|b| *b == 0)
                .filter(|p| !p.is_empty())
                .filter_map(|p| std::str::from_utf8(p).ok())
                .map(|rel| self.root.join(rel))
                .collect()
        })
    }

    /// Walk once per test pattern. Compare stems literally so characters
    /// like brackets in a source name cannot change the glob.
    pub(crate) fn has_test(&self, pattern: &str, rel: &str) -> bool {
        let mut cache = self.test_files.borrow_mut();
        let by_name = cache.entry(pattern.to_owned()).or_insert_with(|| {
            let mut names = BTreeMap::<String, Vec<String>>::new();
            for path in self.collect_files(&[pattern.replace("{name}", "*")], true) {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    names
                        .entry(name.to_owned())
                        .or_default()
                        .push(self.rel(&path));
                }
            }
            names
        });
        let stem = Path::new(rel)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy();
        let name = pattern.rsplit('/').next().unwrap().replace("{name}", &stem);
        by_name
            .get(&name)
            .is_some_and(|paths| paths.iter().any(|p| p != rel))
    }

    pub(crate) fn refresh_inputs(&self) {
        if self.snapshot.is_none() {
            self.globbed.borrow_mut().clear();
        }
    }

    /// Scope ignored inputs to one check. Preflight glob lookups only warm
    /// the cache. During the check, explicit requirements and the check's
    /// own option lookups make matching paths readable, even on cache hits.
    pub(crate) fn with_inputs<'a, T>(
        &self,
        requirements: impl Iterator<Item = &'a [String]>,
        check: impl FnOnce() -> T,
    ) -> T {
        if self.snapshot.is_none() {
            return check();
        }
        let previous = self.generated.replace(Some(BTreeSet::new()));
        for globs in requirements {
            self.files(globs);
        }
        let result = check();
        self.generated.replace(previous);
        result
    }

    /// Input globs prefer the outgoing tree independently.
    pub fn files(&self, globs: &[String]) -> Vec<PathBuf> {
        let mut cache = self.globbed.borrow_mut();
        let mut all = BTreeSet::new();
        for glob in globs {
            let paths = cache.entry(glob.clone()).or_insert_with(|| {
                let found = self.collect_files(std::slice::from_ref(glob), false);
                if found.is_empty() && self.snapshot.is_some() {
                    self.ignored_inputs(glob)
                } else {
                    found.into_iter().collect()
                }
            });
            // A cached glob contains either committed matches or ignored
            // matches, never a mixture.
            if let Some(tree) = &self.snapshot
                && paths
                    .first()
                    .is_some_and(|path| !tree.paths().contains(path))
                && let Some(inputs) = self.generated.borrow_mut().as_mut()
            {
                inputs.extend(paths.iter().cloned());
            }
            all.extend(paths.iter().cloned());
        }
        all.into_iter().collect()
    }

    fn ignored_inputs(&self, pattern: &str) -> Vec<PathBuf> {
        let Ok(glob) = globset::GlobBuilder::new(pattern)
            .literal_separator(true)
            .build()
        else {
            return Vec::new();
        };
        let matcher = glob.compile_matcher();
        // Let Git distinguish ignored build outputs from files someone
        // forgot to add. Limit enumeration to the glob's literal prefix.
        let prefix: PathBuf = pattern
            .split('/')
            .take_while(|p| !p.contains(['*', '?', '[', '{']))
            .collect();
        if prefix
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
        {
            return Vec::new();
        }
        let mut git = crate::git_command(&self.root);
        git.args([
            "ls-files",
            "--others",
            "--ignored",
            "--exclude-standard",
            "-z",
            "--",
        ]);
        if !prefix.as_os_str().is_empty() {
            git.arg(format!(
                ":(literal){}",
                prefix.to_string_lossy().replace('\\', "/")
            ));
        } else if let Some((_, suffix)) = pattern.rsplit_once('.')
            && !suffix.is_empty()
            && suffix.bytes().all(|c| c.is_ascii_alphanumeric())
        {
            // Avoid listing every ignored dependency for e.g. **/*.xlf.
            git.arg(format!("*.{suffix}"));
        }
        let Ok(result) = git.output() else {
            return Vec::new();
        };
        if !result.status.success() {
            return Vec::new();
        }
        result
            .stdout
            .split(|b| *b == 0)
            .filter_map(|s| std::str::from_utf8(s).ok())
            .filter(|rel| !rel.is_empty() && matcher.is_match(rel))
            .map(|rel| self.root.join(rel))
            .filter(|p| {
                p.symlink_metadata().is_ok_and(|m| m.is_file())
                    && dunce::canonicalize(p).is_ok_and(|real| real.starts_with(&self.root))
            })
            .collect()
    }

    fn collect_files(&self, globs: &[String], include_tracked: bool) -> BTreeSet<PathBuf> {
        let mut out = BTreeSet::new();
        for g in globs {
            let Ok(glob) = globset::GlobBuilder::new(g).literal_separator(true).build() else {
                continue;
            };
            let matcher = glob.compile_matcher();
            let prefix: PathBuf = g
                .split('/')
                .take_while(|part| !part.contains(['*', '?', '[', '{']))
                .collect();
            let start = self.root.join(&prefix);
            // Installed packages are not part of the project, unless the glob
            // names them. A project does not always have a `.gitignore`.
            let installed = |path: &Path| {
                !g.contains("node_modules")
                    && path
                        .strip_prefix(&start)
                        .is_ok_and(|p| p.iter().any(|c| c == "node_modules"))
            };
            if self
                .snapshot
                .as_ref()
                .map_or_else(|| start.is_file(), |tree| tree.paths().contains(&start))
            {
                if matcher.is_match(self.rel(&start)) {
                    out.insert(start);
                }
                continue;
            }
            let candidates = match &self.snapshot {
                Some(tree) => Some(tree.paths()),
                None if include_tracked => Some(self.tracked_paths()),
                None => None,
            };
            if let Some(paths) = candidates {
                for path in paths
                    .range(start.clone()..)
                    .take_while(|p| p.starts_with(&start))
                {
                    let suffix = path.strip_prefix(&start).unwrap();
                    if !suffix
                        .components()
                        .any(|c| c.as_os_str().to_string_lossy().starts_with('.'))
                        && !installed(path)
                        && matcher.is_match(self.rel(path))
                        && (self.snapshot.is_some()
                            || path.symlink_metadata().is_ok_and(|m| m.is_file()))
                    {
                        out.insert(path.clone());
                    }
                }
                if self.snapshot.is_some() {
                    continue;
                }
            }
            let named = g.contains("node_modules");
            for entry in ignore::WalkBuilder::new(&start)
                .require_git(false)
                .filter_entry(move |e| named || e.depth() == 0 || e.file_name() != "node_modules")
                .build()
                .flatten()
            {
                let path = entry.path();
                if entry.file_type().is_some_and(|t| t.is_file())
                    && matcher.is_match(self.rel(path))
                {
                    out.insert(path.to_path_buf());
                }
            }
        }
        out
    }

    /// Resolve a Sass URL imported from `from` (a file) the way Sass does:
    /// relative to the file, then the load paths, `node_modules` (also with
    /// a `~` prefix) and tsconfig `paths`. Partials (`_x.scss`) and index
    /// files (`x/_index.scss`) count, and for `@import` (`kind` `import`)
    /// first the import-only files (`_x.import.scss`). `None` for built-in
    /// modules (`sass:math`), URLs and files that do not exist.
    pub fn resolve_scss(&self, from: &Path, url: &str, kind: &str) -> Option<PathBuf> {
        if url.starts_with("sass:") || url.contains("://") || url.starts_with("//") {
            return None;
        }
        let dir = from.parent()?;
        let bare = url.strip_prefix('~').unwrap_or(url);
        let mut bases = Vec::new();
        let import = kind == "import";
        if !url.starts_with('~') {
            bases.push((dir.join(url), import));
            bases.extend(self.load_paths.iter().map(|p| (p.join(url), import)));
        }
        // `node_modules` in this folder and every parent up to the root.
        for d in dir.ancestors() {
            bases.push((d.join("node_modules").join(bare), import));
            if d == self.root {
                break;
            }
        }
        for (alias, targets) in &self.ts_paths {
            if let Some(star) = alias.strip_suffix('*') {
                if let Some(rest) = bare.strip_prefix(star) {
                    for t in targets {
                        let t = t.to_string_lossy().replace('*', rest);
                        bases.push((PathBuf::from(t), import));
                    }
                }
            } else if let Some(rest) = bare.strip_prefix(alias.as_str()) {
                // An exact alias maps to a stylesheet (used as is) or an
                // entry file (`index.ts`: look next to it for the rest).
                if rest.is_empty() || rest.starts_with('/') {
                    for t in targets {
                        if rest.is_empty() {
                            // An explicit stylesheet mapping names the file directly.
                            bases.push((
                                t.clone(),
                                import && t.extension().is_none_or(|ext| ext != "scss"),
                            ));
                        }
                        let base = if self.is_file(&normalize(t)) {
                            t.parent().unwrap_or(t)
                        } else {
                            t
                        };
                        bases.push((base.join(rest.trim_start_matches('/')), import));
                    }
                }
            }
        }
        bases.iter().find_map(|(b, prefer_import)| {
            sass_file(&normalize(b), *prefer_import, |p| self.is_file(p))
        })
    }

    /// Custom properties defined in `file` (whose own facts are given)
    /// and every file it imports, directly or not. Names with `#{...}`
    /// are returned up to the interpolation and end in `*`.
    pub fn defined_with_imports(&self, file: &Path, own: &Facts) -> BTreeSet<String> {
        let imported = self.imported(file, own);
        let all = imported.iter().map(|(_, f)| f).chain([own]);
        all.flat_map(|f| f.defines.iter().map(|d| wildcard(d)))
            .collect()
    }

    /// `file` and its imports on which the parser crashed.
    pub fn crashed(&self, file: &Path, own: &Facts) -> Vec<String> {
        let imported = self.imported(file, own);
        let all = imported.iter().map(|(p, f)| (p.as_path(), f));
        all.chain([(file, own)])
            .filter(|(_, f)| f.crashed)
            .map(|(p, _)| self.rel(p))
            .collect()
    }

    /// Every stylesheet that `file` imports, directly or not.
    fn imported(&self, file: &Path, own: &Facts) -> Vec<(PathBuf, Facts)> {
        let mut out = Vec::new();
        let mut seen = BTreeSet::from([file.to_path_buf()]);
        let mut todo: Vec<(PathBuf, SassImport)> = own
            .imports
            .iter()
            .map(|i| (file.to_path_buf(), i.clone()))
            .collect();
        while let Some((from, i)) = todo.pop() {
            let Some(path) = self.resolve_scss(&from, &i.url, &i.kind) else {
                continue;
            };
            if !seen.insert(path.clone()) {
                continue;
            }
            if let Some(f) = self.facts(&path) {
                todo.extend(f.imports.iter().map(|u| (path.clone(), u.clone())));
                out.push((path, f));
            }
        }
        out
    }

    /// Resolve templateUrl relative to each candidate component, searching
    /// the template folder and its ancestors up to the Duxit project root.
    pub fn component_handles_keys(&self, template: &Path) -> bool {
        let template = normalize(template);
        let Some(parent) = template.parent() else {
            return false;
        };
        let handles = |path: &Path| {
            let Some(dir) = path.parent() else {
                return false;
            };
            self.facts(path).is_some_and(|f| {
                f.keyboard_templates
                    .iter()
                    .any(|u| normalize(&dir.join(u)) == template)
            })
        };
        let dirs = parent.ancestors().take_while(|d| d.starts_with(&self.root));
        if let Some(tree) = &self.snapshot {
            // Group the immutable paths once. Walking the entire committed
            // tree for each template would make root-level lookups expensive.
            let scripts = self.snapshot_scripts.get_or_init(|| {
                let mut by_dir = HashMap::<PathBuf, Vec<PathBuf>>::new();
                for path in tree.paths() {
                    if path.extension().is_some_and(|x| x == "ts")
                        && let Some(dir) = path.parent()
                        && dir.starts_with(&self.root)
                    {
                        by_dir.entry(dir.to_owned()).or_default().push(path.clone());
                    }
                }
                by_dir
            });
            return dirs
                .filter_map(|dir| scripts.get(dir))
                .flatten()
                .any(|p| handles(p));
        }
        // Re-read directory entries on disk so editors see added or deleted components.
        dirs.filter_map(|dir| std::fs::read_dir(dir).ok())
            .flatten()
            .flatten()
            .any(|entry| {
                let path = entry.path();
                path.extension().is_some_and(|x| x == "ts") && path.is_file() && handles(&path)
            })
    }
}

/// `--op-space-#{$i}` → `--op-space-*`.
fn wildcard(name: &str) -> String {
    match name.find("#{") {
        Some(p) => format!("{}*", &name[..p]),
        None => name.to_string(),
    }
}

/// Is `name` in `defined` (as is, or by a `prefix*` entry)? A `prefix*`
/// entry counts only if it is longer than `rule_prefix`: a token loop
/// that defines `--op-#{$name}` must not make every `--op-` name valid.
pub fn is_defined(defined: &BTreeSet<String>, name: &str, rule_prefix: &str) -> bool {
    defined.contains(name)
        || defined.iter().any(|d| {
            d.strip_suffix('*')
                .is_some_and(|p| p.len() > rule_prefix.len() && name.starts_with(p))
        })
}

pub(crate) fn facts_of(path: &Path, src: &str) -> Facts {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    if matches!(ext, "xlf" | "xliff") {
        return Facts {
            ids: xlf_ids(src),
            ..Facts::default()
        };
    }
    let mut errors = Vec::new();
    let (templates, module, sheet) = parse_file(&format!("x.{ext}"), src, &mut errors);
    let found = properties::collect(src, &templates, module.as_ref(), sheet.as_ref());
    Facts {
        crashed: found.crashed || errors.iter().any(|e| e.2.contains(PARSER_CRASHED)),
        defines: found.defines,
        imports: found.imports,
        reads: found.reads.iter().map(Property::glob).collect(),
        sets: found.sets.iter().map(Property::glob).collect(),
        keyboard_templates: module
            .filter(|_| ext == "ts")
            .into_iter()
            .flat_map(|m| m.template_urls)
            .filter_map(|(url, owner)| handles_keys(&src[owner.start..owner.end]).then_some(url))
            .collect(),
        ..Facts::default()
    }
}

/// The file Sass loads for `base`: the file itself, its partial, `.scss` /
/// `.css` added, or an index file in the folder.
fn sass_file(base: &Path, import: bool, is_file: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let name = base.file_name()?.to_str()?;
    let dir = base.parent()?;
    let has_ext = [".scss", ".sass", ".css"].iter().any(|e| name.ends_with(e));
    let mut candidates: Vec<PathBuf> = Vec::new();
    if import && (!has_ext || name.ends_with(".scss")) {
        let stem = name.strip_suffix(".scss").unwrap_or(name);
        candidates.extend([
            dir.join(format!("{stem}.import.scss")),
            dir.join(format!("_{stem}.import.scss")),
        ]);
    }
    if has_ext {
        candidates.extend([base.to_path_buf(), dir.join(format!("_{name}"))]);
    } else {
        candidates.extend([
            dir.join(format!("{name}.scss")),
            dir.join(format!("_{name}.scss")),
            dir.join(format!("{name}.css")),
            dir.join(format!("_{name}.css")),
        ]);
        if import {
            candidates.extend([
                base.join("_index.import.scss"),
                base.join("index.import.scss"),
            ]);
        }
        candidates.extend([
            base.join("_index.scss"),
            base.join("index.scss"),
            base.join("_index.css"),
            base.join("index.css"),
        ]);
    }
    candidates.into_iter().find(|c| is_file(c))
}

/// Remove `.` and `..` without touching the file system.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

/// tsconfig `compilerOptions.paths` (with `baseUrl`), from
/// `tsconfig.base.json` (Nx) or `tsconfig.json` at the root. Targets are
/// absolute. A file that is missing or not valid JSON (with comments) gives
/// no paths.
fn ts_paths(root: &Path, read: impl Fn(&Path) -> Option<String>) -> Vec<(String, Vec<PathBuf>)> {
    let Some(text) = ["tsconfig.base.json", "tsconfig.json"]
        .iter()
        .find_map(|f| read(&root.join(f)))
    else {
        return Vec::new();
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&strip_jsonc(crate::no_bom(&text)))
    else {
        return Vec::new();
    };
    let options = &json["compilerOptions"];
    let base = root.join(options["baseUrl"].as_str().unwrap_or("."));
    let Some(paths) = options["paths"].as_object() else {
        return Vec::new();
    };
    paths
        .iter()
        .map(|(alias, targets)| {
            let targets = targets
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|t| t.as_str())
                .map(|t| normalize(&base.join(t)))
                .collect();
            (alias.clone(), targets)
        })
        .collect()
}

/// JSON with comments and trailing commas (tsconfig) → JSON.
fn strip_jsonc(text: &str) -> String {
    // Pass 1 drops comments, pass 2 drops commas before `}` or `]`.
    let mut out = String::with_capacity(text.len());
    for pass in 0..2 {
        let src = if pass == 0 {
            text.to_string()
        } else {
            std::mem::take(&mut out)
        };
        let b = src.as_bytes();
        let mut i = 0;
        while i < b.len() {
            match b[i] {
                b'"' => {
                    let start = i;
                    i += 1;
                    while i < b.len() && b[i] != b'"' {
                        i += if b[i] == b'\\' { 2 } else { 1 };
                    }
                    i = (i + 1).min(b.len());
                    out.push_str(&src[start..i]);
                    continue;
                }
                b'/' if pass == 0 && b.get(i + 1) == Some(&b'/') => {
                    i = src[i..].find('\n').map_or(b.len(), |p| i + p);
                    continue;
                }
                b'/' if pass == 0 && b.get(i + 1) == Some(&b'*') => {
                    i = src[i + 2..].find("*/").map_or(b.len(), |p| i + 2 + p + 2);
                    continue;
                }
                b',' if pass == 1 && src[i + 1..].trim_start().starts_with(['}', ']']) => {}
                _ => {
                    let len = src[i..].chars().next().map_or(1, char::len_utf8);
                    out.push_str(&src[i..i + len]);
                    i += len;
                    continue;
                }
            }
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn resolves_sass_urls() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, "app/a.component.scss", "");
        write(root, "app/_mixins.scss", "");
        write(root, "app/tokens/_index.scss", "");
        write(root, "styles/_theme.scss", "");
        write(root, "node_modules/pkg/_vars.scss", "");
        write(root, "libs/ui/src/index.ts", "");
        write(root, "libs/ui/src/styles/_ui.scss", "");
        write(root, "libs/kit/styles/x.css", "");
        write(root, "styles/tokens.scss", "");
        write(root, "styles/_tokens.import.scss", "");
        write(root, "app/_skin.scss", "");
        write(root, "app/_skin.import.scss", "");
        write(
            root,
            "tsconfig.base.json",
            "{\n // Nx\n \"compilerOptions\": { \"paths\": {\n  \"@acme/ui\": [\"libs/ui/src/index.ts\"],\n  \"@acme/kit/*\": [\"libs/kit/*\"], /* c */\n  \"@theme\": [\"styles/tokens.scss\"],\n } }\n}\n",
        );
        let index = Index::new(root, &["styles".into()]);
        let from = root.join("app/a.component.scss");
        let r = |u: &str| index.resolve_scss(&from, u, "use").map(|p| index.rel(&p));
        assert_eq!(r("./mixins").as_deref(), Some("app/_mixins.scss"));
        assert_eq!(r("tokens").as_deref(), Some("app/tokens/_index.scss"));
        assert_eq!(r("theme").as_deref(), Some("styles/_theme.scss"));
        assert_eq!(
            r("pkg/vars").as_deref(),
            Some("node_modules/pkg/_vars.scss")
        );
        assert_eq!(
            r("~pkg/vars").as_deref(),
            Some("node_modules/pkg/_vars.scss")
        );
        assert_eq!(
            r("@acme/ui/styles/ui").as_deref(),
            Some("libs/ui/src/styles/_ui.scss")
        );
        assert_eq!(
            r("@acme/kit/styles/x").as_deref(),
            Some("libs/kit/styles/x.css")
        );
        assert_eq!(r("@theme").as_deref(), Some("styles/tokens.scss"));
        assert_eq!(
            index.resolve_scss(&from, "@theme", "import"),
            Some(root.join("styles/tokens.scss"))
        );
        // `@import` prefers the import-only file; `@use` never loads it.
        assert_eq!(r("skin").as_deref(), Some("app/_skin.scss"));
        let imported = index
            .resolve_scss(&from, "skin", "import")
            .map(|p| index.rel(&p));
        assert_eq!(imported.as_deref(), Some("app/_skin.import.scss"));
        assert_eq!(r("sass:math"), None);
        assert_eq!(r("missing"), None);
    }

    #[test]
    fn follows_imports_and_caches_facts() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, "a.scss", "@use 'b';\n.a { color: var(--x); }\n");
        write(root, "_b.scss", "@forward 'c';\n:root { --b: 1; }\n");
        write(
            root,
            "_c.scss",
            "@use 'b';\n:root { --c: 1; --s-#{$i}: 2; }\n",
        );
        let index = Index::new(root, &[]);
        let own = index.facts(&root.join("a.scss")).unwrap();
        assert_eq!(
            own.imports,
            [SassImport {
                kind: "use".into(),
                url: "b".into()
            }]
        );
        let defined = index.defined_with_imports(&root.join("a.scss"), &own);
        assert_eq!(
            defined,
            BTreeSet::from(["--b".into(), "--c".into(), "--s-*".into()])
        );
        assert!(is_defined(&defined, "--s-4", "--") && !is_defined(&defined, "--x", "--"));
        // A wildcard no longer than the rule's prefix proves nothing.
        assert!(!is_defined(&defined, "--s-4", "--s-"));
        index.save();
        assert_eq!(
            std::fs::read_to_string(root.join(".duxit/cache/.gitignore")).unwrap(),
            "*\n"
        );
        let cached = Index::new(root, &[]);
        assert_eq!(cached.cache.borrow().entries.len(), 3);
        assert!(!*cached.dirty.borrow());
        assert_eq!(
            cached.facts(&root.join("_b.scss")).unwrap().defines,
            ["--b"]
        );
        assert!(
            !*cached.dirty.borrow(),
            "a cache hit does not rewrite the cache"
        );
    }

    #[test]
    fn only_the_owning_component_counts() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(
            root,
            "components.ts",
            r#"
          @Component({templateUrl: './views/menu.html'}) class Menu {}
          @Component({templateUrl: './views/other.html'}) class Other {
            @HostListener('keydown') onKey() {}
          }
        "#,
        );
        let index = Index::new(root, &[]);
        assert!(!index.component_handles_keys(&root.join("views/menu.html")));
        assert!(index.component_handles_keys(&root.join("views/other.html")));
    }

    #[cfg(unix)]
    #[test]
    fn local_components_can_be_symlinked() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(
            root,
            "lib/real.ts",
            "@Component({templateUrl: './menu.html'}) class Menu { @HostListener('keyup') key() {} }",
        );
        std::os::unix::fs::symlink("lib/real.ts", root.join("menu.ts")).unwrap();
        assert!(Index::new(root, &[]).component_handles_keys(&root.join("menu.html")));
    }

    #[test]
    fn component_lookup_stops_at_the_project_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("app");
        let template = root.join("views/menu.html");
        write(&root, "views/menu.html", "<ul role='menu'></ul>");
        write(
            dir.path(),
            "outside.ts",
            "@Component({ templateUrl: './app/views/menu.html' })\nclass M { @HostListener('keydown') k() {} }",
        );
        let index = Index::new(&root, &[]);
        assert!(!index.component_handles_keys(&template));
        write(
            &root,
            "inside.ts",
            "@Component({ templateUrl: './views/menu.html' })\nclass M { @HostListener('keydown') k() {} }",
        );
        assert!(index.component_handles_keys(&template));
        std::fs::remove_file(root.join("inside.ts")).unwrap();
        assert!(!index.component_handles_keys(&template));
    }

    #[test]
    fn xlf_ids_and_templates() {
        let xlf = "<xliff><file><body>\n<trans-unit id=\"cart.title\" datatype=\"html\">\n\
                   <unit id='x2'>\n<trans-units id=\"no\">\n\
                   <!-- <trans-unit id=\"old\"></trans-unit> -->\n\
                   <trans-unit datatype=\"a>b\"\n  id = \"live\"/>\n\
                   <source><![CDATA[<trans-unit id=\"cdata\">]]></source>\n</body></file></xliff>";
        assert_eq!(xlf_ids(xlf), ["cart.title", "x2", "live"]);
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            "m.component.ts",
            "@Component({ templateUrl: './m.component.html' })\nclass M { @HostListener('keydown') k() {} }\n",
        );
        write(dir.path(), "m.component.html", "");
        write(dir.path(), "n.component.html", "");
        let index = Index::new(dir.path(), &[]);
        assert!(index.component_handles_keys(&dir.path().join("m.component.html")));
        assert!(!index.component_handles_keys(&dir.path().join("n.component.html")));
        assert_eq!(index.files(&["**/*.html".into()]).len(), 2);
    }
}
