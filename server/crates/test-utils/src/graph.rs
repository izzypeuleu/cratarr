//! The workspace's crate graph, read from its manifests (0.20's flat crate graph; its ratchet starts in 0.19, the owner
//! 2026-12-06): which workspace packages each package's `[dependencies]` name, and each package's production lines. The
//! shape a build waits on: the levels (the longest chain of packages, counted in packages: a build compiles a level after the
//! one below it) and the heaviest chain (the chain with the most production lines: what one change at its foot rebuilds).
//! Reading is [`workspace`]; every decision is pure ([`name_of`], [`uses_of`], [`members_of`], [`shape`]).

use std::collections::BTreeMap;
use std::path::Path;

/// A package of the workspace: its name, the workspace packages its `[dependencies]` name (dev and build ones left out: no
/// release build has them), and its production lines (not blank, test code left out, by [`crate::code::walk`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    pub uses: Vec<String>,
    pub lines: usize,
}

/// The graph's shape ([`shape`]).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Shape {
    /// The longest chain of packages, counted in packages.
    pub levels: usize,
    /// The chain with the most production lines, from its top package down.
    pub heaviest: Vec<String>,
    /// Its production lines.
    pub heaviest_lines: usize,
    /// Every package's production lines.
    pub lines: usize,
}

impl Shape {
    /// The heaviest chain's share of all production lines, in whole percent (rounded down).
    pub fn heaviest_percent(&self) -> usize {
        if self.lines == 0 { 0 } else { self.heaviest_lines * 100 / self.lines }
    }
}

/// A manifest's `[package] name`. Pure.
pub fn name_of(manifest: &str) -> Option<String> {
    let mut section = String::new();
    for line in manifest.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.starts_with('[') {
            section = line.to_string();
            continue;
        }
        if section == "[package]" {
            if let Some((key, value)) = line.split_once('=') {
                if key.trim() == "name" {
                    return value.trim().strip_prefix('"').and_then(|v| v.split('"').next()).map(str::to_string);
                }
            }
        }
    }
    None
}

/// The packages a manifest's `[dependencies]` (and any `[target.….dependencies]`) name whose names start with `prefix`, in
/// the manifest's order: `name.workspace = true`, `name = "1"` and `name = { … }` alike. Pure.
pub fn uses_of(manifest: &str, prefix: &str) -> Vec<String> {
    let (mut uses, mut section) = (Vec::new(), String::new());
    for line in manifest.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.starts_with('[') {
            section = line.to_string();
            continue;
        }
        // `[dev-dependencies]` and `[build-dependencies]` (and their `[target.…]` forms) end `-dependencies]`: no release build
        // has them.
        let dependencies = section == "[dependencies]" || (section.starts_with("[target.") && section.ends_with(".dependencies]"));
        if !dependencies || line.is_empty() {
            continue;
        }
        let name = line.split([' ', '.', '=']).next().unwrap_or("");
        if name.starts_with(prefix) {
            uses.push(name.to_string());
        }
    }
    uses
}

/// The workspace manifest's `members`, each a path (`"crates/*"` as it is: [`workspace`] lists such a folder). Pure.
pub fn members_of(manifest: &str) -> Vec<String> {
    let (mut members, mut section, mut open) = (Vec::new(), String::new(), false);
    for line in manifest.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if !open && line.starts_with('[') {
            section = line.to_string();
            continue;
        }
        let list = if open {
            line
        } else if section == "[workspace]" && line.split('=').next().is_some_and(|k| k.trim() == "members") {
            open = true;
            line.split_once('[').map_or("", |(_, rest)| rest)
        } else {
            continue;
        };
        let (items, closed) = match list.split_once(']') {
            Some((items, _)) => (items, true),
            None => (list, false),
        };
        members.extend(items.split('"').skip(1).step_by(2).map(str::to_string));
        if closed {
            break;
        }
    }
    members
}

/// The graph's shape: levels and the heaviest chain. A use of a package not in `packages` (outside the workspace) is left
/// out. `Err` names a cycle (cargo refuses one, so it is a wrong table). Pure.
pub fn shape(packages: &[Package]) -> Result<Shape, String> {
    let by_name: BTreeMap<&str, &Package> = packages.iter().map(|p| (p.name.as_str(), p)).collect();
    // Each package's (levels, heaviest lines, heaviest chain) from it down, worked out once; `path` finds a cycle.
    fn down<'a>(
        name: &'a str,
        by_name: &BTreeMap<&'a str, &'a Package>,
        done: &mut BTreeMap<&'a str, (usize, usize, Vec<String>)>,
        path: &mut Vec<&'a str>,
    ) -> Result<(), String> {
        if done.contains_key(name) {
            return Ok(());
        }
        if let Some(at) = path.iter().position(|p| *p == name) {
            let mut cycle: Vec<&str> = path[at..].to_vec();
            cycle.push(name);
            return Err(format!("a cycle: {}", cycle.join(" > ")));
        }
        let package = by_name[name];
        path.push(name);
        let (mut levels, mut heavy, mut chain) = (0, 0, Vec::new());
        for used in package.uses.iter().filter(|u| by_name.contains_key(u.as_str())) {
            down(by_name[used.as_str()].name.as_str(), by_name, done, path)?;
            let (l, h, c) = &done[used.as_str()];
            levels = levels.max(*l);
            if *h > heavy {
                (heavy, chain) = (*h, c.clone());
            }
        }
        path.pop();
        chain.insert(0, name.to_string());
        done.insert(name, (levels + 1, heavy + package.lines, chain));
        Ok(())
    }
    let mut done = BTreeMap::new();
    for package in packages {
        down(package.name.as_str(), &by_name, &mut done, &mut Vec::new())?;
    }
    let mut shape = Shape { lines: packages.iter().map(|p| p.lines).sum(), ..Shape::default() };
    // In name order, a tie keeps the first: the same graph gives the same chain.
    for (levels, heavy, chain) in done.values() {
        shape.levels = shape.levels.max(*levels);
        if *heavy > shape.heaviest_lines {
            (shape.heaviest_lines, shape.heaviest) = (*heavy, chain.clone());
        }
    }
    Ok(shape)
}

/// The workspace under `server` (its `Cargo.toml`'s members; a member ending in `/*` is each folder under it with a
/// `Cargo.toml`), each package with its uses of the workspace's own packages (`cratarr-`) and its production lines.
pub fn workspace(server: impl AsRef<Path>) -> std::io::Result<Vec<Package>> {
    let server = server.as_ref();
    let manifest = |dir: &Path| std::fs::read_to_string(dir.join("Cargo.toml")).map(|t| t.replace("\r\n", "\n"));
    let mut dirs = Vec::new();
    for member in members_of(&manifest(server)?) {
        match member.strip_suffix("/*") {
            Some(parent) => {
                let mut under: Vec<_> = std::fs::read_dir(server.join(parent))?
                    .filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| p.join("Cargo.toml").is_file())
                    .collect();
                under.sort();
                dirs.extend(under);
            }
            None => dirs.push(server.join(member)),
        }
    }
    let mut packages = BTreeMap::new();
    for dir in dirs {
        let text = manifest(&dir)?;
        let Some(name) = name_of(&text) else { continue };
        let source = dir.join("src");
        let lines = if source.is_dir() {
            crate::code::walk(&source)?.iter().map(|(_, code)| code.lines().filter(|l| !l.trim().is_empty()).count()).sum()
        } else {
            0
        };
        packages.insert(name.clone(), Package { name, uses: uses_of(&text, "cratarr-"), lines });
    }
    Ok(packages.into_values().collect())
}

#[cfg(test)]
mod tests;
