//! `paula arch rust`: the core packages of each Rust module declared hexagonal in
//! `paula.toml` reach no infrastructure crate and no adapter member.
//!
//! Each core member is resolved ALONE (`cargo tree -p <member>`): one workspace-wide
//! graph unifies features, so an adapter enabling `lib/db` would show `sqlx` under a
//! clean core. Every feature of the member is on except the declared wire ones, so an
//! optional dependency counts, while a derive that plugs on the data model
//! (`utoipa::ToSchema`) may stay behind its wire feature. What a wire feature only
//! brings in together with another one is still a violation: cargo resolves that too,
//! see [`Member::hidden_hits`]. `{p}` names PACKAGES, so
//! `db = { package = "sqlx" }` is still sqlx. The walk is transitive over normal and
//! build edges on every target; dev-dependencies are out, so a core test may drive an
//! adapter.
//!
//! `cargo tree` text is read rather than `cargo metadata` JSON: a JSON parser is
//! `serde_json`, which paula forbids in its own core.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::config::{self, ConfigError, Exception, Forbidden, Hexagonal, Lang, Module};
use crate::report::{Report, exit, see};
use crate::rules::Rule;
use crate::support::paths::normalize;
use crate::support::process;

mod sides;

use sides::Merged;

/// The command name, first word of every line this check writes.
pub const PREFIX: &str = "arch rust";

#[derive(Debug, thiserror::Error)]
pub enum ArchError {
    #[error("{PREFIX}: {0}")]
    Config(#[from] ConfigError),
    #[error(
        "{PREFIX}: no core declared — the check would pass having checked nothing; \
         declare it in {}:\n\n    [[module]]\n    path = \"<cargo workspace dir>\"\n    \
         lang = \"rust\"\n\n    [module.hexagonal]\n    core = [\"<member>\"]\n",
        .root.join(config::FILE_NAME).display()
    )]
    NoDeclaration { root: PathBuf },
    #[error("{PREFIX}: `cargo {command}` failed in {}:\n{detail}", .dir.display())]
    Cargo {
        dir: PathBuf,
        command: String,
        detail: String,
    },
    #[error(
        "{PREFIX}: `cargo tree -p {member}` in {}: expected its first line to be \
         `0{member} v…`, got {}; cannot read the dependency tree",
        .dir.display(), .first.as_deref().map_or_else(|| "no output".to_owned(), |l| format!("`{l}`"))
    )]
    UnexpectedTree {
        dir: PathBuf,
        member: String,
        first: Option<String>,
    },
    #[error("{PREFIX}: {}: cannot read: {source}", .path.display())]
    ReadManifest { path: PathBuf, source: io::Error },
    #[error("{PREFIX}: {}: {source}", .path.display())]
    ParseManifest {
        path: PathBuf,
        source: toml::de::Error,
    },
    #[error(
        "{PREFIX}: {}: core names {}, not a workspace member (members: {})",
        .module.display(), .names.join(", "), .members.join(", ")
    )]
    UnknownCore {
        module: PathBuf,
        names: Vec<String>,
        members: Vec<String>,
    },
    #[error(
        "{PREFIX}: {}: wire-features names {}, a feature of no core member",
        .module.display(), .names.join(", ")
    )]
    StrayWire { module: PathBuf, names: Vec<String> },
}

impl ArchError {
    /// A declaration to fix is a violation; a tool or file that cannot be read is not.
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Config(e) => e.exit_code(),
            Self::Cargo { .. }
            | Self::UnexpectedTree { .. }
            | Self::ReadManifest { .. }
            | Self::ParseManifest { .. } => exit::CANNOT_ANSWER,
            Self::NoDeclaration { .. } | Self::UnknownCore { .. } | Self::StrayWire { .. } => {
                exit::VIOLATION
            }
        }
    }
}

/// Why a core package must not reach a crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Infrastructure,
    Adapter,
}

/// A forbidden crate or adapter member reached from a core package, with its path.
#[derive(Debug, PartialEq, Eq)]
pub struct Hit {
    pub core: String,
    pub dep: String,
    pub kind: Kind,
    pub path: Vec<String>,
    /// Reached only when a wire feature and another one are on together.
    pub mixed: bool,
}

#[derive(Debug)]
pub struct ModuleReport {
    pub path: PathBuf,
    pub core: Vec<String>,
    pub wire: Vec<String>,
    pub violations: Vec<Hit>,
    /// Packages that declare both a web framework and a database driver.
    pub merged: Vec<Merged>,
    /// Forbidden edges a declared exception tolerates, with its reason.
    pub tolerated: Vec<(Hit, String)>,
    /// Exceptions that matched no reached crate.
    pub stale: Vec<Exception>,
    /// Why each forbidden crate is forbidden, for the violation lines.
    pub reasons: BTreeMap<String, String>,
}

impl ModuleReport {
    fn clean(&self) -> bool {
        self.violations.is_empty() && self.stale.is_empty() && self.merged.is_empty()
    }
}

/// `paula arch rust`: stdout carries verdicts and tolerated edges, stderr violations.
pub fn run(root: &Path) -> Report {
    match check(root) {
        Ok(modules) => {
            let mut report = Report::default();
            for m in &modules {
                render_module(m, &mut report.out, &mut report.err);
            }
            let failed = modules.iter().filter(|m| !m.clean()).count();
            if failed == 0 {
                report.say(&format!("{PREFIX}: {} module(s) in order.", modules.len()));
            } else {
                report.exit = exit::VIOLATION;
                report.warn(&format!(
                    "{PREFIX}: {failed} of {} module(s) break the dependency rule.",
                    modules.len()
                ));
            }
            report
        }
        Err(e) => Report::stopped(e.exit_code(), e),
    }
}

fn render_module(m: &ModuleReport, out: &mut String, err: &mut String) {
    let module = m.path.display();
    for (hit, reason) in &m.tolerated {
        let _ = writeln!(
            out,
            "{PREFIX}: {module}: tolerated: {} reaches {}: {} (reason: {reason})",
            hit.core,
            hit.dep,
            hit.path.join(" → ")
        );
    }
    if !m.violations.is_empty() {
        render_violations(m, err);
    }
    for e in &m.stale {
        let _ = writeln!(
            err,
            "{PREFIX}: {module}: stale exception {} -> {}: no core package reaches that \
             forbidden crate; remove it from {}",
            e.from,
            e.to,
            config::FILE_NAME
        );
    }
    if !m.violations.is_empty() || !m.stale.is_empty() {
        let _ = writeln!(
            err,
            "{PREFIX}: {module}: why and how to fix it: {}",
            see(Rule::HexagonalBoundaries)
        );
    }
    for p in &m.merged {
        render_merged(m, p, err);
    }
    if m.clean() {
        let off = if m.wire.is_empty() {
            String::new()
        } else {
            format!(", wire features {} off", m.wire.join(", "))
        };
        let _ = writeln!(
            out,
            "{PREFIX}: {module}: core {} — no infrastructure crate, no adapter member{off}",
            m.core.join(", ")
        );
    }
}

fn render_merged(m: &ModuleReport, p: &Merged, err: &mut String) {
    let _ = writeln!(
        err,
        "{PREFIX}: {}: {} depends on both {} (web) and {} (database), so a query can sit in \
         a request handler; move the queries to a package of their own, behind a port of \
         the core — {}",
        m.path.display(),
        p.package,
        p.web.join(", "),
        p.database.join(", "),
        see(Rule::WebAndDatabaseApart)
    );
}

/// The violation block: one line per forbidden crate or adapter reached, with why.
fn render_violations(m: &ModuleReport, err: &mut String) {
    let module = m.path.display();
    let _ = writeln!(
        err,
        "{PREFIX}: {module}: the core depends on what it must not (dependencies point \
         inward, so the domain survives a change of database, framework or transport):"
    );
    for hit in &m.violations {
        let why = match hit.kind {
            Kind::Infrastructure => "an infrastructure crate",
            Kind::Adapter => "a non-core workspace member (an adapter)",
        };
        let mut path = hit.path.join(" → ");
        if hit.mixed {
            path.push_str(" (only when a wire feature and another one are both on)");
        }
        let because = match (hit.kind, m.reasons.get(&hit.dep)) {
            (Kind::Infrastructure, Some(reason)) => format!(" ({reason})"),
            (Kind::Infrastructure, None) | (Kind::Adapter, _) => String::new(),
        };
        let _ = writeln!(
            err,
            "  - {} reaches {}, {why}: {path}{because}",
            hit.core, hit.dep
        );
    }
}

/// Checks every Rust module of `root/paula.toml` that declares a hexagonal core.
fn check(root: &Path) -> Result<Vec<ModuleReport>, ArchError> {
    let no_declaration = || ArchError::NoDeclaration {
        root: root.to_path_buf(),
    };
    let config = config::load(root)?.ok_or_else(no_declaration)?;
    let builtin = &config::builtin()?.rust.forbidden;
    let mut modules = Vec::new();
    for module in &config.modules {
        match module.lang {
            Lang::Rust => {
                if let Some(hex) = &module.hexagonal {
                    modules.push(check_module(root, module, hex, builtin)?);
                }
            }
        }
    }
    if modules.is_empty() {
        return Err(no_declaration());
    }
    Ok(modules)
}

#[tracing::instrument(
    level = "debug",
    skip_all,
    fields(
        module = %module.path.display(),
        core = ?hex.core,
        wire = ?hex.wire_features,
        forbid_extend = ?hex.forbid.extend,
        exceptions = hex.exceptions.len(),
    )
)]
fn check_module(
    root: &Path,
    module: &Module,
    hex: &Hexagonal,
    builtin: &[Forbidden],
) -> Result<ModuleReport, ArchError> {
    let dir = module_dir(root, &module.path);
    let members = members(&dir)?;
    let unknown: Vec<String> = hex
        .core
        .iter()
        .filter(|n| !members.contains_key(*n))
        .cloned()
        .collect();
    if !unknown.is_empty() {
        return Err(ArchError::UnknownCore {
            module: module.path.clone(),
            names: unknown,
            members: members.keys().cloned().collect(),
        });
    }
    let mut tables = BTreeMap::new();
    for name in &hex.core {
        if let Some(manifest) = members.get(name) {
            tables.insert(name.clone(), declared_features(manifest)?);
        }
    }
    // A misspelt wire feature would be switched ON, and its red would blame the crate.
    let stray: Vec<String> = hex
        .wire_features
        .iter()
        .filter(|f| !tables.values().any(|t| t.contains_key(*f)))
        .cloned()
        .collect();
    if !stray.is_empty() {
        return Err(ArchError::StrayWire {
            module: module.path.clone(),
            names: stray,
        });
    }
    let reasons = forbidden(builtin, hex);
    let forbidden: BTreeSet<&str> = reasons.keys().map(String::as_str).collect();
    let mut hits = Vec::new();
    for (name, table) in &tables {
        let member = Member {
            dir: &dir,
            name,
            features: table,
            members: &members,
            core: &hex.core,
            forbidden: &forbidden,
        };
        hits.extend(member.hits(&hex.wire_features)?);
    }
    let mut report = sort_hits(module, hex, hits, reasons);
    report.merged = sides::check(&members, &hex.core, builtin)?;
    Ok(report)
}

/// One core package, and what its dependency trees are read against.
struct Member<'a> {
    dir: &'a Path,
    name: &'a str,
    features: &'a Features,
    members: &'a BTreeMap<String, PathBuf>,
    core: &'a [String],
    forbidden: &'a BTreeSet<&'a str>,
}

impl Member<'_> {
    fn hits(&self, wire: &[String]) -> Result<Vec<Hit>, ArchError> {
        let on = enabled_features(self.features, wire);
        let hits = self.walk(&Graph::parse(&self.tree(&on, ALL_EDGES)?), &[]);
        let wire: Vec<String> = wire
            .iter()
            .filter(|f| self.features.contains_key(*f))
            .cloned()
            .collect();
        if wire.is_empty() {
            return Ok(once_per_crate(hits));
        }
        // Normal edges alone first: resolver 2 can build a dependency for the build script
        // with features ours does not have, and that path must not stand in for ours.
        let normal = self.hidden_hits(&on, &wire, NORMAL_EDGES)?;
        let all = self.hidden_hits(&on, &wire, ALL_EDGES)?;
        Ok(once_per_crate(hits.into_iter().chain(normal).chain(all)))
    }

    /// What only a mix of features brings in. A feature that includes a wire one
    /// (`full = ["openapi", "dep:sqlx"]`) is off with it, so the checked tree misses what
    /// it adds, and so do the wire features alone. With everything on it shows: a path
    /// neither of them has.
    fn hidden_hits(
        &self,
        on: &[String],
        wire: &[String],
        edges: &str,
    ) -> Result<Vec<Hit>, ArchError> {
        let checked = self.tree(on, edges)?;
        let wire = self.tree(wire, edges)?;
        let all: Vec<String> = self.features.keys().cloned().collect();
        let all = self.tree(&all, edges)?;
        let known = [Graph::parse(&checked), Graph::parse(&wire)];
        Ok(self.walk(&Graph::parse(&all), &known))
    }

    /// The package's dependency tree with exactly `features` on.
    fn tree(&self, features: &[String], edges: &str) -> Result<String, ArchError> {
        let tree = cargo(self.dir, &tree_args(self.name, features, edges))?;
        rooted_at(self.dir, self.name, &tree)?;
        Ok(tree)
    }

    fn walk(&self, graph: &Graph, known: &[Graph]) -> Vec<Hit> {
        walk(graph, known, |dep| {
            if self.forbidden.contains(dep) {
                Some(Kind::Infrastructure)
            } else if self.members.contains_key(dep) && !self.core.iter().any(|c| c == dep) {
                Some(Kind::Adapter)
            } else {
                None
            }
        })
    }
}

/// Each crate is reported once per core package, by the first path that reaches it.
fn once_per_crate(hits: impl IntoIterator<Item = Hit>) -> Vec<Hit> {
    let mut seen = BTreeSet::new();
    hits.into_iter()
        .filter(|h| seen.insert(h.dep.clone()))
        .collect()
}

/// Where cargo runs: the module path under the root, the root itself for `.`, so a
/// message names `a`, not `a/.`.
fn module_dir(root: &Path, path: &Path) -> PathBuf {
    let path = normalize(path);
    if path.as_os_str().is_empty() {
        root.to_path_buf()
    } else {
        root.join(path)
    }
}

/// The built-in forbidden crates, then the module's `forbid.extend`, each with why. An
/// extension never replaces a built-in reason.
fn forbidden(builtin: &[Forbidden], hex: &Hexagonal) -> BTreeMap<String, String> {
    let mut reasons: BTreeMap<String, String> = builtin
        .iter()
        .map(|f| (f.krate.clone(), f.reason.clone()))
        .collect();
    for name in &hex.forbid.extend {
        reasons
            .entry(name.clone())
            .or_insert_with(|| format!("forbid.extend in {}", config::FILE_NAME));
    }
    reasons
}

/// Splits hits into violations and tolerated edges; unused exceptions are stale.
fn sort_hits(
    module: &Module,
    hex: &Hexagonal,
    hits: Vec<Hit>,
    reasons: BTreeMap<String, String>,
) -> ModuleReport {
    let mut used = vec![false; hex.exceptions.len()];
    let mut violations = Vec::new();
    let mut tolerated = Vec::new();
    for hit in hits {
        let found = match hit.kind {
            // An adapter edge is never tolerated: it inverts the hexagon itself.
            Kind::Adapter => None,
            Kind::Infrastructure => hex
                .exceptions
                .iter()
                .zip(used.iter_mut())
                .find(|(e, _)| e.from == hit.core && e.to == hit.dep),
        };
        match found {
            Some((e, u)) => {
                *u = true;
                tolerated.push((hit, e.reason.clone()));
            }
            None => violations.push(hit),
        }
    }
    let stale = hex
        .exceptions
        .iter()
        .zip(&used)
        .filter(|(_, u)| !**u)
        .map(|(e, _)| Exception {
            from: e.from.clone(),
            to: e.to.clone(),
            reason: e.reason.clone(),
        })
        .collect();
    ModuleReport {
        path: module.path.clone(),
        core: hex.core.clone(),
        wire: hex.wire_features.clone(),
        violations,
        merged: Vec::new(),
        tolerated,
        stale,
        reasons,
    }
}

const ALL_EDGES: &str = "normal,build";
const NORMAL_EDGES: &str = "normal";

fn tree_args(name: &str, features: &[String], edges: &str) -> Vec<String> {
    let mut args: Vec<String> = [
        "tree",
        "-p",
        name,
        "-e",
        edges,
        "--target",
        "all",
        "--no-default-features",
        "--prefix",
        "depth",
        "--format",
        "{p}|{f}",
        // A CI that forces color would wrap the `(*)` mark in escapes.
        "--color",
        "never",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    if !features.is_empty() {
        args.push("--features".to_owned());
        args.push(features.join(","));
    }
    args
}

fn cargo(dir: &Path, args: &[String]) -> Result<String, ArchError> {
    let failed = |detail: String| ArchError::Cargo {
        dir: dir.to_path_buf(),
        command: args.first().cloned().unwrap_or_default(),
        detail,
    };
    let out = process::run("cargo", args, dir).map_err(|e| failed(e.to_string()))?;
    if !out.status.success() {
        return Err(failed(String::from_utf8_lossy(&out.stderr).into_owned()));
    }
    String::from_utf8(out.stdout).map_err(|e| failed(format!("output is not UTF-8: {e}")))
}

/// The walk reads depths, so a tree it cannot read would report clean having walked
/// nothing: its first line must be the member itself, at depth 0.
fn rooted_at(dir: &Path, member: &str, tree: &str) -> Result<(), ArchError> {
    let first = tree.lines().next();
    if first
        .and_then(parse_tree_line)
        .map(|(depth, p)| (depth, package_name(p)))
        == Some((0, member))
    {
        tracing::debug!(member, lines = tree.lines().count(), "core tree read");
        return Ok(());
    }
    Err(ArchError::UnexpectedTree {
        dir: dir.to_path_buf(),
        member: member.to_owned(),
        first: first.map(str::to_owned),
    })
}

/// Workspace members by package name, to their manifest path.
fn members(dir: &Path) -> Result<BTreeMap<String, PathBuf>, ArchError> {
    let args = [
        "tree",
        "--workspace",
        "--depth",
        "0",
        "--prefix",
        "none",
        "--color",
        "never",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .chain(["--format".to_owned(), "{p}".to_owned()])
    .collect::<Vec<_>>();
    let text = cargo(dir, &args)?;
    Ok(text.lines().filter_map(parse_member).collect())
}

/// `name v0.1.0 (/abs/dir)` → (`name`, `/abs/dir/Cargo.toml`).
fn parse_member(line: &str) -> Option<(String, PathBuf)> {
    let line = line.trim_end();
    let line = line.strip_suffix(" (proc-macro)").unwrap_or(line);
    let (name, rest) = line.split_once(" v")?;
    let (_, dir) = rest.split_once(" (")?;
    let dir = dir.strip_suffix(')')?;
    Some((name.to_owned(), Path::new(dir).join("Cargo.toml")))
}

type Features = BTreeMap<String, Vec<String>>;

/// The manifest's `[features]`, plus the implicit feature cargo creates for each
/// optional dependency no feature names as `dep:<name>`.
fn declared_features(manifest: &Path) -> Result<Features, ArchError> {
    let text = fs::read_to_string(manifest).map_err(|source| ArchError::ReadManifest {
        path: manifest.to_path_buf(),
        source,
    })?;
    let table: toml::Table = toml::from_str(&text).map_err(|source| ArchError::ParseManifest {
        path: manifest.to_path_buf(),
        source,
    })?;
    Ok(features_of(&table))
}

fn features_of(manifest: &toml::Table) -> Features {
    let mut features: Features = manifest
        .get("features")
        .and_then(toml::Value::as_table)
        .map(|t| t.iter().map(|(k, v)| (k.clone(), strings(v))).collect())
        .unwrap_or_default();
    let mut sections: Vec<&toml::Table> = Vec::new();
    let targets = manifest.get("target").and_then(toml::Value::as_table);
    for t in std::iter::once(manifest).chain(
        targets
            .into_iter()
            .flat_map(|t| t.values().filter_map(toml::Value::as_table)),
    ) {
        for key in ["dependencies", "build-dependencies"] {
            if let Some(deps) = t.get(key).and_then(toml::Value::as_table) {
                sections.push(deps);
            }
        }
    }
    for deps in sections {
        for (name, spec) in deps {
            let optional = spec
                .get("optional")
                .and_then(toml::Value::as_bool)
                .unwrap_or(false);
            let explicit = format!("dep:{name}");
            let named = features.values().flatten().any(|e| *e == explicit);
            if optional && !named {
                features
                    .entry(name.clone())
                    .or_insert_with(|| vec![explicit]);
            }
        }
    }
    features
}

fn strings(v: &toml::Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(toml::Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Every feature except the wire ones and those that turn a wire one back on.
fn enabled_features(table: &Features, wire: &[String]) -> Vec<String> {
    table
        .keys()
        .filter(|f| !reaches_wire(table, f, wire, &mut BTreeSet::new()))
        .cloned()
        .collect()
}

/// A feature that includes a wire feature — `default`, an umbrella `full` — would turn
/// it back on. Only plain names include features: `dep:x` and `x/feat` name dependencies.
fn reaches_wire<'a>(
    table: &'a Features,
    feature: &'a str,
    wire: &[String],
    seen: &mut BTreeSet<&'a str>,
) -> bool {
    if wire.iter().any(|w| w == feature) {
        return true;
    }
    if !seen.insert(feature) {
        return false;
    }
    table.get(feature).is_some_and(|entries| {
        entries
            .iter()
            .filter(|e| !e.contains([':', '/']))
            .any(|e| reaches_wire(table, e, wire, seen))
    })
}

/// `cargo tree --prefix depth --format "{p}|{f}"` output. A node is a package with its
/// features: resolver 2 can build one version twice, with a different subtree each time.
/// Cargo prints a shared subtree once and marks the other places `(*)`, so the lines
/// alone would lose what hangs below them.
struct Graph<'t> {
    root: Option<&'t str>,
    children: BTreeMap<&'t str, Vec<&'t str>>,
}

impl<'t> Graph<'t> {
    fn parse(tree: &'t str) -> Self {
        let mut children: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        let mut path: Vec<&str> = Vec::new();
        for (depth, node) in tree.lines().filter_map(parse_tree_line) {
            path.truncate(depth);
            if let Some(parent) = path.last() {
                let siblings = children.entry(parent).or_default();
                if !siblings.contains(&node) {
                    siblings.push(node);
                }
            }
            path.push(node);
        }
        Self {
            root: path.first().copied(),
            children,
        }
    }

    fn children(&self, node: &str) -> impl Iterator<Item = &'t str> {
        self.children.get(node).into_iter().flatten().copied()
    }
}

/// Each forbidden package the root reaches, by a shortest path. Nothing below a reported
/// one is followed. A path some `known` graph has whole, package by package, does not count:
/// sharing only its edges would let two harmless halves hide a new path.
fn walk<'t>(
    graph: &Graph<'t>,
    known: &[Graph<'t>],
    kind_of: impl Fn(&str) -> Option<Kind>,
) -> Vec<Hit> {
    // Where the same path leads in each known graph. Features are left out of the
    // comparison, since they differ between trees; one path can then lead to two nodes.
    let roots: BTreeSet<(usize, &str)> = known
        .iter()
        .enumerate()
        .filter_map(|(i, g)| Some((i, g.root?)))
        .collect();
    let mut hits = Vec::new();
    let mut seen = BTreeSet::new();
    let mut queue = VecDeque::new();
    queue.extend(graph.root.map(|root| (vec![root], roots)));
    while let Some((path, places)) = queue.pop_front() {
        let parent = path.last().copied().unwrap_or_default();
        for node in graph.children(parent) {
            let places: BTreeSet<(usize, &str)> = places
                .iter()
                .filter_map(|(i, place)| Some((*i, known.get(*i)?.children(place))))
                .flat_map(|(i, nodes)| nodes.map(move |n| (i, n)))
                .filter(|(_, n)| package(n) == package(node))
                .collect();
            let mut path = path.clone();
            path.push(node);
            match kind_of(package_name(node)) {
                Some(kind) if places.is_empty() => hits.push(hit(&path, kind, !known.is_empty())),
                // A known forbidden crate may still gain another one below it.
                Some(_) | None => {
                    if seen.insert((node, places.clone())) {
                        queue.push_back((path, places));
                    }
                }
            }
        }
    }
    hits
}

fn hit(path: &[&str], kind: Kind, mixed: bool) -> Hit {
    let path: Vec<String> = path.iter().map(|p| package_name(p).to_owned()).collect();
    Hit {
        core: path.first().cloned().unwrap_or_default(),
        dep: path.last().cloned().unwrap_or_default(),
        kind,
        path,
        mixed,
    }
}

/// `<depth><name> v<version> (<source>)|<features> (*)` → (depth, the rest without the
/// mark).
fn parse_tree_line(line: &str) -> Option<(usize, &str)> {
    let digits = line.find(|c: char| !c.is_ascii_digit())?;
    let depth = line.get(..digits)?.parse().ok()?;
    let node = line.get(digits..)?.trim_end();
    let node = node.strip_suffix(" (*)").unwrap_or(node);
    let name = package_name(node);
    (node.contains(" v") && !name.is_empty() && !name.contains(char::is_whitespace))
        .then_some((depth, node))
}

/// `<name> v<version> (<source>)`: a graph can hold two versions of one crate.
fn package(node: &str) -> &str {
    node.rsplit_once('|').map_or(node, |(package, _)| package)
}

fn package_name(node: &str) -> &str {
    node.split_once(" v").map_or(node, |(name, _)| name)
}

#[cfg(test)]
mod tests;
