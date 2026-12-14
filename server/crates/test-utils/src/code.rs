//! Cratarr's own code read as text (the owner, 2026-12-02: "robust architecture, no fragility"): the one way a check reads
//! Rust code as text. A file's production code ([`production`]) is the file with every item a test gate marks left out,
//! wherever it stands: `#[cfg(test)]`, `#[cfg(any(test, …))]`, `#[cfg(all(test, …))]`, `#[cfg(feature = "test-utils")]` (an
//! item a test build has and a release build has not, [`test_only`]), and nothing of a file under `#![cfg(test)]`. So no gated
//! item above the production code cuts a check short (a cut at the first gate did, G3's test seams above the code), and no
//! test's own text stands in for the code a check reads. `cfg(not(test))`, `cfg_attr(test, …)` and any other condition stay:
//! they are production code. Line ends are `\n` whatever the file has.
//!
//! Which files are production code is the module tree's word, never a file's name: a package's crate roots (`src/lib.rs`,
//! `src/main.rs`, `src/bin/*.rs`) and every module they declare outside a test gate. [`file`] reads one file so, [`module`] a
//! module with the modules it declares, [`files`] lists a folder's files of production code and [`walk`] reads them. [`whole`]
//! reads a file as it is, for a check that must read a test, and [`rust_files`] lists every .rs, for the guard that no check
//! reads the code another way (`tests/guard.rs`).

use std::path::{Path, PathBuf};

/// Whether a `cfg` predicate (what `#[cfg(…)]` holds) marks test code: false in a release build (no `test`, no feature
/// `test-utils`), true in a test build. Any other condition (`unix`, `feature = "ts"`, `debug_assertions`) is taken as
/// holding in both, so an item it marks is production code. A predicate that does not parse marks none. Pure.
pub fn test_only(cfg: &str) -> bool {
    matches!((value(cfg, Build { test: false }), value(cfg, Build { test: true })), (Some(false), Some(true)))
}

/// Whether a `cfg` predicate holds in a release build (any condition but `test` and `test-utils` taken as holding): whether
/// a `cfg_attr` on it applies to production code. Pure.
pub fn holds_in_release(cfg: &str) -> bool {
    value(cfg, Build { test: false }) == Some(true)
}

/// A whole predicate's value in `build`; none where it does not parse to its end.
fn value(cfg: &str, build: Build) -> Option<bool> {
    let t = tokens(cfg);
    let mut at = 0;
    eval(&t, &mut at, build).filter(|_| at == t.len())
}

/// A file's production code: `text` with every item a test gate marks left out ([`test_only`]), from its attribute to its
/// end, with the rest of that line where nothing but a comment follows; nothing at all of a file gated whole (`#![cfg(test)]`).
/// An item ends at its `;`, or at the `}` closing its body (a value, `const`, `static` or `let`, at its `;` though its value
/// holds braces); a member of a body (a field, a variant, an arm, a statement) at its `,` or `;`, or where its body closes.
/// Line ends are made `\n`. Brackets and attributes are read outside comments and string, raw string and char literals: a
/// literal's own "#[cfg(test)]" or line `}` is text, not code. Pure.
pub fn production(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    let c: Vec<char> = text.chars().collect();
    if gated_whole(&c) {
        return String::new();
    }
    let mut out = String::with_capacity(text.len());
    let (mut i, mut line_start) = (0, true);
    while i < c.len() {
        if line_start
            && let Some((cfg, _)) = cfg_at(&c, i, "#[cfg(")
            && test_only(&cfg)
        {
            while out.ends_with(' ') || out.ends_with('\t') {
                out.pop();
            }
            i = item_end(&c, i);
            // The rest of its line, where nothing but a comment follows (else what follows is code, and stays).
            let mut j = i;
            while j < c.len() && (c[j] == ' ' || c[j] == '\t') {
                j += 1;
            }
            if j >= c.len() || c[j] == '\n' || source_at(&c, j, "//") {
                while j < c.len() && c[j] != '\n' {
                    j += 1;
                }
                i = j + 1;
                line_start = true;
            }
            continue;
        }
        let j = past_literal(&c, i);
        if j > i {
            out.extend(&c[i..j]);
            line_start = false;
            i = j;
            continue;
        }
        out.push(c[i]);
        line_start = c[i] == '\n' || (line_start && c[i].is_whitespace());
        i += 1;
    }
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// A file's production code as it is on disk ([`production`]), the file alone.
pub fn file(path: impl AsRef<Path>) -> std::io::Result<String> {
    Ok(production(&std::fs::read_to_string(path)?))
}

/// A module's production code: its file's, then that of each module it declares outside a test gate (`mod x;`, its
/// `#[path]` heeded, within an inline `mod y { … }` too), in the order declared, each with its own. A module a test gate
/// declares (`#[cfg(test)] mod x_tests;`) is no part of it, nor is a file no module declares: no build compiles either.
pub fn module(path: impl AsRef<Path>) -> std::io::Result<String> {
    let path = path.as_ref();
    let mut out = String::new();
    for p in tree(path, crate_root(path))? {
        out += &file(&p)?;
    }
    Ok(out)
}

/// Every file of production code under `root`, by path: of each package holding `root` or under it (its `Cargo.toml`), the
/// files of its crates' module trees from the roots its manifest gives (its library, its binaries, its build script: `roots_of`,
/// Cargo's defaults where it names none). A package's `tests/`, a module a test gate declares and a file no module declares are
/// not production code. Paths start with `root` as given.
pub fn files(root: impl AsRef<Path>) -> std::io::Result<Vec<PathBuf>> {
    let given = root.as_ref();
    let at = given.canonicalize()?;
    let mut packages: Vec<PathBuf> = at.ancestors().find(|d| d.join("Cargo.toml").is_file()).map(Path::to_path_buf).into_iter().collect();
    packages.extend(dirs(&at)?.into_iter().filter(|d| d.join("Cargo.toml").is_file()));
    let mut out = Vec::new();
    for package in packages {
        for top in crate_roots(&package)? {
            for p in tree(&top, true)? {
                if let Ok(rel) = p.strip_prefix(&at) {
                    out.push(given.join(rel));
                }
            }
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// Every file of production code under `root` with its production code, each file alone ([`files`], [`file`]), by path.
pub fn walk(root: impl AsRef<Path>) -> std::io::Result<Vec<(PathBuf, String)>> {
    files(root)?
        .into_iter()
        .map(|p| {
            let code = file(&p)?;
            Ok((p, code))
        })
        .collect()
}

/// The server's sources: each crate's under `crates` (a crate added later among them as it comes), sorted, then the server
/// package's own (`crates/../src`). What a guard over the whole server walks ([`walk`]).
pub fn server_sources(crates: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut all = Vec::new();
    for e in std::fs::read_dir(crates)? {
        let src = e?.path().join("src");
        if src.is_dir() {
            all.push(src);
        }
    }
    all.sort();
    all.push(crates.join("..").join("src"));
    Ok(all)
}

/// Each `<name>: <type>` in `code` whose name is one of `names` and whose type is a bare number: `i64`, `Option<i64>`, `&[i64]`,
/// `Vec<i64>` or a set of them. What the id guards read (SCENARIOS-S3 I4, I5): a field, parameter or binding that names an id
/// of its own as a number.
pub fn bare_numbers(code: &str, names: &[&str]) -> Vec<String> {
    bare_of(code, names, &["i64"])
}

/// [`bare_numbers`] for a key written as text (SCENARIOS-S3 I6): `String` or `&str`, alone, optional or in a list or set.
pub fn bare_strings(code: &str, names: &[&str]) -> Vec<String> {
    bare_of(code, names, &["String", "&str"])
}

/// Each `<name>: <type>` in `code` whose name is one of `names` and whose type is one of `bare` as it is, optional, in a slice,
/// a `Vec` or a set (by reference or not).
fn bare_of(code: &str, names: &[&str], bare: &[&str]) -> Vec<String> {
    let forms: Vec<String> = bare
        .iter()
        .flat_map(|b| ["{}", "Option<{}>", "&[{}]", "Vec<{}>", "BTreeSet<{}>", "HashSet<{}>", "&BTreeSet<{}>", "&HashSet<{}>"].map(|f| f.replace("{}", b)))
        .collect();
    let mut found = Vec::new();
    for (at, _) in code.match_indices(':') {
        let before = &code[..at];
        let name = before.rsplit(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).next().unwrap_or_default();
        if !names.contains(&name) || before.ends_with(':') || code[at + 1..].starts_with(':') {
            continue;
        }
        let ty: String = code[at + 1..].trim_start().chars().take_while(|c| !matches!(c, ',' | ')' | '\n' | '=' | '{' | ';')).collect();
        let ty = ty.trim().replace(' ', "");
        if forms.iter().any(|f| *f == ty) {
            found.push(format!("{name}: {ty}"));
        }
    }
    found
}

/// Each function's parameter list in `code`: from `fn name(` (or `fn name<…>(`) to its closing bracket. What the id guards
/// read a function's parameters by (SCENARIOS-S3 I6): a closure's or a view's field of the same name is not one.
pub fn parameters(code: &str) -> Vec<&str> {
    let mut all = Vec::new();
    for (at, _) in code.match_indices("fn ") {
        if code[..at].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let name_end = at + 3 + code[at + 3..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(0);
        let mut i = name_end;
        if code[i..].starts_with('<') {
            let mut depth = 0;
            for (j, c) in code[i..].char_indices() {
                match c {
                    '<' => depth += 1,
                    // A return type's arrow (`Fn() -> T`) closes nothing.
                    '>' if !code[..i + j].ends_with('-') => depth -= 1,
                    _ => {}
                }
                if depth == 0 {
                    i += j + 1;
                    break;
                }
            }
        }
        if !code[i..].starts_with('(') {
            continue;
        }
        let mut depth = 0;
        for (j, c) in code[i..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                all.push(&code[i + 1..i + j]);
                break;
            }
        }
    }
    all
}

/// A file as it is, its line ends `\n`: for a check that must read a test too (a test of the tests, the guard).
pub fn whole(path: impl AsRef<Path>) -> std::io::Result<String> {
    Ok(std::fs::read_to_string(path)?.replace("\r\n", "\n"))
}

/// Every .rs file under `root`, test or not, declared or not, by path: for the guard alone, which must read them all.
pub fn rust_files(root: impl AsRef<Path>) -> std::io::Result<Vec<PathBuf>> {
    let mut out: Vec<PathBuf> = Vec::new();
    for dir in std::iter::once(root.as_ref().to_path_buf()).chain(dirs(root.as_ref())?) {
        for entry in std::fs::read_dir(&dir)? {
            let path = entry?.path();
            if path.is_file() && path.extension().is_some_and(|x| x == "rs") {
                out.push(path);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// A module `mod name;` declares from a file: the inline modules it stands in (their folders before its own), and its
/// `#[path = "…"]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declared {
    pub within: Vec<String>,
    pub name: String,
    pub path: Option<String>,
}

/// The modules `code` (a file's production code, its test gates gone) declares from files: each `mod name;` with the inline
/// modules it stands in and its path: a `#[path = "…"]`, or a `#[cfg_attr(…, path = "…")]` whose condition holds in a release
/// build ([`holds_in_release`]; `cfg_attr(test, path = …)` is a test build's path, not production's). A module under any other
/// gate (`cfg(target_arch = "wasm32")`, a feature's) is declared: production code of some build. An inline `mod name { … }` is
/// code, not a declaration; a `mod` in a comment or a literal is text. Pure.
pub fn declared(code: &str) -> Vec<Declared> {
    let c: Vec<char> = code.chars().collect();
    let (mut out, mut within, mut depth, mut path) = (Vec::new(), Vec::<(String, i32)>::new(), 0i32, None::<String>);
    let mut i = 0;
    while i < c.len() {
        if source_at(&c, i, "#[path") || source_at(&c, i, "#[cfg_attr(") {
            let end = attribute_end(&c, i);
            let attribute: String = c[i..end].iter().collect();
            if let Some(p) = path_of(&attribute) {
                path = Some(p);
            }
            i = end;
            continue;
        }
        let j = past_literal(&c, i);
        if j > i {
            i = j;
            continue;
        }
        let word_start = i == 0 || !(c[i - 1].is_alphanumeric() || c[i - 1] == '_');
        if word_start && source_at(&c, i, "mod") && c.get(i + 3).is_some_and(|x| x.is_whitespace()) {
            let mut k = i + 3;
            while k < c.len() && c[k].is_whitespace() {
                k += 1;
            }
            let start = k;
            while k < c.len() && (c[k].is_alphanumeric() || c[k] == '_') {
                k += 1;
            }
            let name: String = c[start..k].iter().collect();
            while k < c.len() && c[k].is_whitespace() {
                k += 1;
            }
            match c.get(k) {
                Some(';') if !name.is_empty() => {
                    out.push(Declared { within: within.iter().map(|(n, _)| n.clone()).collect(), name, path: path.take() });
                    i = k + 1;
                    continue;
                }
                Some('{') if !name.is_empty() => {
                    within.push((name, depth));
                    depth += 1;
                    path = None;
                    i = k + 1;
                    continue;
                }
                _ => {}
            }
        }
        match c[i] {
            '{' => {
                depth += 1;
                path = None;
            }
            '}' => {
                depth -= 1;
                if within.last().is_some_and(|(_, d)| *d == depth) {
                    within.pop();
                }
                path = None;
            }
            ';' => path = None,
            _ => {}
        }
        i += 1;
    }
    out
}

/// The path an attribute gives a module in a release build: a `#[path = "p"]`'s, or a `#[cfg_attr(pred, path = "p")]`'s where
/// `pred` holds in one. None for any other attribute. Pure.
fn path_of(attribute: &str) -> Option<String> {
    let inner = attribute.trim().strip_prefix("#[")?.strip_suffix(']')?.trim();
    let given = if inner.starts_with("path") {
        inner
    } else {
        let args = inner.strip_prefix("cfg_attr(")?.strip_suffix(')')?;
        // The condition runs to the first comma outside its brackets; what it gives follows.
        let mut depth = 0;
        let (comma, _) = args.char_indices().find(|(_, ch)| {
            match ch {
                '(' => depth += 1,
                ')' => depth -= 1,
                ',' if depth == 0 => return true,
                _ => {}
            }
            false
        })?;
        if !holds_in_release(&args[..comma]) {
            return None;
        }
        args[comma + 1..].trim()
    };
    let value = given.strip_prefix("path")?.trim_start().strip_prefix('=')?.trim_start().strip_prefix('"')?;
    value.split('"').next().map(str::to_string)
}

/// The .rs files `code` (a file's production code) includes whole, `include!("…")`, as written (from the file's folder). An
/// included file is production code where its includer is: the walk follows it. Pure.
pub fn included(code: &str) -> Vec<String> {
    let c: Vec<char> = code.chars().collect();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < c.len() {
        let word_start = i == 0 || !(c[i - 1].is_alphanumeric() || c[i - 1] == '_');
        if word_start && source_at(&c, i, "include!(") {
            let mut k = i + "include!(".len();
            while k < c.len() && c[k].is_whitespace() {
                k += 1;
            }
            if c.get(k) == Some(&'"') {
                let end = past_literal(&c, k);
                let text: String = c[k + 1..end.saturating_sub(1).max(k + 1)].iter().collect();
                if text.ends_with(".rs") {
                    out.push(text);
                }
                i = end;
                continue;
            }
        }
        let j = past_literal(&c, i);
        i = if j > i { j } else { i + 1 };
    }
    out
}

/// The module at `path` (`root`: a crate's root) and the files of every module it declares outside a test gate or includes,
/// depth first, in the order declared; each file once, however often it is declared (two `#[path]` to one file, one back to
/// an ancestor).
fn tree(path: &Path, root: bool) -> std::io::Result<Vec<PathBuf>> {
    let (mut out, mut stack, mut seen) = (Vec::new(), vec![(path.to_path_buf(), root)], std::collections::HashSet::new());
    while let Some((p, root)) = stack.pop() {
        if !seen.insert(p.clone()) {
            continue;
        }
        let code = file(&p)?;
        let dir = p.parent().map(Path::to_path_buf).unwrap_or_default();
        // A crate root and a `mod.rs` are mod-rs files: their modules stand beside them.
        let mod_rs = root || p.file_stem().is_some_and(|s| s == "mod");
        let mut children: Vec<PathBuf> = declared(&code).iter().filter_map(|d| submodule(&p, mod_rs, d)).collect();
        children.extend(included(&code).iter().map(|f| dir.join(f)).filter(|f| f.is_file()));
        out.push(p);
        stack.extend(children.into_iter().rev().map(|c| (c, false)));
    }
    Ok(out)
}

/// The file of module `d` that `parent` declares, as Rust finds it. `parent` a mod-rs file (a crate's root, a `mod.rs`): from
/// its own folder; any other: from the folder named as it. Then the inline modules it stands in, as folders, then `name.rs` or
/// `name/mod.rs`. A path attribute: from `parent`'s folder where it stands in no inline module, else from where its inline
/// modules' folders are.
fn submodule(parent: &Path, mod_rs: bool, d: &Declared) -> Option<PathBuf> {
    let dir = parent.parent()?;
    let stem = parent.file_stem()?.to_str()?;
    let mut base = if mod_rs { dir.to_path_buf() } else { dir.join(stem) };
    base.extend(&d.within);
    if let Some(p) = &d.path {
        let from = if d.within.is_empty() { dir.to_path_buf() } else { base };
        return Some(from.join(p)).filter(|p| p.is_file());
    }
    [base.join(format!("{}.rs", d.name)), base.join(&d.name).join("mod.rs")].into_iter().find(|p| p.is_file())
}

/// Whether `path` is one of its package's crate roots (as its manifest has them, [`crate_roots`]): a root's modules stand beside
/// it, whatever its name.
fn crate_root(path: &Path) -> bool {
    let Ok(at) = path.canonicalize() else { return false };
    at.ancestors()
        .skip(1)
        .find(|d| d.join("Cargo.toml").is_file())
        .and_then(|package| crate_roots(package).ok())
        .is_some_and(|roots| roots.iter().any(|r| r.canonicalize().is_ok_and(|r| r == at)))
}

/// A package's crate roots, as its `Cargo.toml` and Cargo's defaults have them: its library (`[lib] path`, else `src/lib.rs`), its
/// binaries (each `[[bin]] path`, else `src/main.rs` and every `src/bin/*.rs`) and its build script (`[package] build`, else a
/// `build.rs`; none with `build = false`), where they are.
fn crate_roots(package: &Path) -> std::io::Result<Vec<PathBuf>> {
    let manifest = std::fs::read_to_string(package.join("Cargo.toml")).unwrap_or_default();
    let roots = roots_of(&manifest);
    let src = package.join("src");
    let mut out: Vec<PathBuf> = Vec::new();
    out.push(package.join(roots.lib.as_deref().unwrap_or("src/lib.rs")));
    if roots.bins.is_empty() {
        out.push(src.join("main.rs"));
        if src.join("bin").is_dir() {
            let mut bins = std::fs::read_dir(src.join("bin"))?.map(|e| e.map(|e| e.path())).collect::<std::io::Result<Vec<_>>>()?;
            bins.retain(|p| p.extension().is_some_and(|x| x == "rs"));
            bins.sort();
            out.extend(bins);
        }
    } else {
        out.extend(roots.bins.iter().map(|b| package.join(b)));
    }
    match roots.build {
        Some(Some(b)) => out.push(package.join(b)),
        Some(None) => {}
        None => out.push(package.join("build.rs")),
    }
    out.retain(|p| p.is_file());
    Ok(out)
}

/// What a manifest says of a package's crate roots: its library's path, its binaries' paths, its build script (`Some(None)`:
/// `build = false`; `None`: not said).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Roots {
    pub lib: Option<String>,
    pub bins: Vec<String>,
    pub build: Option<Option<String>>,
}

/// A manifest's crate roots ([`Roots`]): the `path` of `[lib]` and of each `[[bin]]`, and `[package] build`. Pure.
pub fn roots_of(manifest: &str) -> Roots {
    let (mut roots, mut section) = (Roots::default(), String::new());
    for line in manifest.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.starts_with('[') {
            section = line.to_string();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let (key, value) = (key.trim(), value.trim());
        let text = value.strip_prefix('"').and_then(|v| v.split('"').next()).map(str::to_string);
        match (section.as_str(), key) {
            ("[lib]", "path") => roots.lib = text,
            ("[[bin]]", "path") => roots.bins.extend(text),
            ("[package]", "build") => roots.build = Some(if value == "false" { None } else { text }),
            _ => {}
        }
    }
    roots
}

/// Every folder under `root` (itself not among them), a build's `target`, `node_modules` and hidden folders left out.
fn dirs(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    let (mut out, mut stack) = (Vec::new(), vec![root.to_path_buf()]);
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let path = entry?.path();
            let skipped = path.file_name().and_then(|n| n.to_str()).is_none_or(|n| n == "target" || n == "node_modules" || n.starts_with('.'));
            if path.is_dir() && !skipped {
                out.push(path.clone());
                stack.push(path);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// A build a predicate is read in: a test build or a release one.
#[derive(Clone, Copy)]
struct Build {
    test: bool,
}

#[derive(Debug, PartialEq)]
enum Token {
    Word(String),
    Text(String),
    Open,
    Close,
    Comma,
    Equals,
}

/// A predicate's words, strings, brackets, commas and `=`.
fn tokens(s: &str) -> Vec<Token> {
    let c: Vec<char> = s.chars().collect();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < c.len() {
        match c[i] {
            '(' => out.push(Token::Open),
            ')' => out.push(Token::Close),
            ',' => out.push(Token::Comma),
            '=' => out.push(Token::Equals),
            '"' => {
                let (mut text, mut j) = (String::new(), i + 1);
                while j < c.len() && c[j] != '"' {
                    if c[j] == '\\' {
                        j += 1;
                    }
                    if let Some(x) = c.get(j) {
                        text.push(*x);
                    }
                    j += 1;
                }
                out.push(Token::Text(text));
                i = j;
            }
            x if x.is_alphanumeric() || x == '_' => {
                let mut j = i;
                while j < c.len() && (c[j].is_alphanumeric() || c[j] == '_') {
                    j += 1;
                }
                out.push(Token::Word(c[i..j].iter().collect()));
                i = j;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    out
}

/// The value in `build` of the predicate at `at` in `t`, `at` moved past it; none where it does not parse.
fn eval(t: &[Token], at: &mut usize, build: Build) -> Option<bool> {
    let Token::Word(word) = t.get(*at)? else { return None };
    *at += 1;
    match (word.as_str(), t.get(*at)) {
        ("any" | "all" | "not", Some(Token::Open)) => {
            *at += 1;
            let mut values = Vec::new();
            while !matches!(t.get(*at), Some(Token::Close)) {
                values.push(eval(t, at, build)?);
                match t.get(*at) {
                    Some(Token::Comma) => *at += 1,
                    Some(Token::Close) => {}
                    _ => return None,
                }
            }
            *at += 1;
            match word.as_str() {
                "any" => Some(values.iter().any(|v| *v)),
                "all" => Some(values.iter().all(|v| *v)),
                _ if values.len() == 1 => Some(!values[0]),
                _ => None,
            }
        }
        (_, Some(Token::Equals)) => {
            *at += 1;
            let Token::Text(value) = t.get(*at)? else { return None };
            *at += 1;
            Some(if word == "feature" && value == "test-utils" { build.test } else { true })
        }
        ("test", _) => Some(build.test),
        _ => Some(true),
    }
}

/// The predicate of an attribute opening with `open` (`#[cfg(` or `#![cfg(`) at `i`, over lines, its strings as text; and
/// past its `]`. None where none opens there.
fn cfg_at(c: &[char], i: usize, open: &str) -> Option<(String, usize)> {
    if !source_at(c, i, open) {
        return None;
    }
    let start = i + open.chars().count();
    let (mut depth, mut j) = (1, start);
    while j < c.len() {
        let k = past_literal(c, j);
        if k > j {
            j = k;
            continue;
        }
        match c[j] {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            _ => {}
        }
        j += 1;
    }
    (c.get(j + 1) == Some(&']')).then(|| (c[start..j].iter().collect(), j + 2))
}

/// Whether the file is gated whole: a test gate among its inner attributes (`#![cfg(test)]`), before its first item.
fn gated_whole(c: &[char]) -> bool {
    let mut i = 0;
    while i < c.len() {
        if c[i].is_whitespace() {
            i += 1;
        } else if source_at(c, i, "//") || source_at(c, i, "/*") {
            i = past_literal(c, i);
        } else if source_at(c, i, "#![") {
            if let Some((cfg, _)) = cfg_at(c, i, "#![cfg(")
                && test_only(&cfg)
            {
                return true;
            }
            i = attribute_end(c, i);
        } else {
            return false;
        }
    }
    false
}

/// Past the attribute at `i` (`#[…]`, `#![…]`): its brackets counted outside literals.
fn attribute_end(c: &[char], mut i: usize) -> usize {
    let mut depth = 0;
    while i < c.len() {
        let k = past_literal(c, i);
        if k > i {
            i = k;
            continue;
        }
        match c[i] {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    c.len()
}

/// Whether `c` holds `s` at `i`.
fn source_at(c: &[char], i: usize, s: &str) -> bool {
    s.chars().enumerate().all(|(k, x)| c.get(i + k) == Some(&x))
}

/// The words an item starts with, of which the first says it is one (`fn`, `struct`, `impl`, `mod`, `use`, `const`…), and those
/// of a block statement, which ends where its body does as an item (`if`, `match`, `for`, `while`, `loop`); any other is a
/// member of a body.
const ITEM_WORDS: [&str; 21] = [
    "fn", "async", "unsafe", "const", "static", "let", "struct", "enum", "union", "impl", "mod", "trait", "type", "use", "extern", "macro_rules",
    "if", "match", "for", "while", "loop",
];

/// Past what a test gate at `i` marks. An item (a macro's too, `thread_local! { … }`): its `;` at depth 0, or the `}` bringing
/// the depth back to 0 (a value, `const`, `static` or `let`, and a `use`, run to their `;`). A member of a body (a field, a variant, an arm, a
/// statement): its `,` or `;` at depth 0, outside a type's `<…>` (`HashMap<String, u8>,`). Either: where a closer would take
/// the depth below 0, its body's end, left in place. What it is is read from its first words at depth 0, at the first `=`, `{`,
/// `(`, `:`, `,` or `;` after them.
fn item_end(c: &[char], mut i: usize) -> usize {
    let (mut depth, mut angles, mut head) = (0i32, 0i32, String::new());
    let (mut item, mut value) = (None::<bool>, false);
    while i < c.len() {
        let j = past_literal(c, i);
        if j > i {
            i = j;
            continue;
        }
        let ch = c[i];
        if depth == 0 && item.is_none() && matches!(ch, '=' | '{' | '(' | ':' | ',' | ';') {
            let words: Vec<&str> = head.split(|x: char| !(x.is_alphanumeric() || x == '_')).filter(|w| !w.is_empty() && *w != "pub").collect();
            if let Some(first) = words.first() {
                item = Some(ITEM_WORDS.contains(first) || head.contains('!'));
                // To its `;`: a value (`const`, `static`, `let`, not `const fn`), and a `use`, whose braces are a list.
                value = (matches!(*first, "const" | "static" | "let") && !matches!(words.get(1).copied(), Some("fn" | "unsafe" | "async" | "extern")))
                    || *first == "use";
            } else if ch == '{' {
                // A bare block (`#[cfg(test)] { … }` among statements): it ends at its own `}`.
                item = Some(true);
            }
        }
        // A member's type may hold commas in its `<…>`: counted for members alone (`->` and `=>` are no brackets).
        if depth == 0 && item == Some(false) {
            let before = if i > 0 { c[i - 1] } else { ' ' };
            match ch {
                '<' => angles += 1,
                '>' if angles > 0 && before != '-' && before != '=' => angles -= 1,
                _ => {}
            }
        }
        match ch {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' if depth == 0 => return i,
            ')' | ']' => depth -= 1,
            '}' => {
                depth -= 1;
                if depth == 0 && item == Some(true) && !value {
                    return i + 1;
                }
            }
            ';' if depth == 0 => return i + 1,
            ',' if depth == 0 && angles == 0 && item == Some(false) => return i + 1,
            _ if depth == 0 => head.push(ch),
            _ => {}
        }
        i += 1;
    }
    c.len()
}

/// Past the comment or literal that starts at `i` (a line comment: to its line's end), or `i` itself when none does.
fn past_literal(c: &[char], i: usize) -> usize {
    let n = c.len();
    let in_word = i > 0 && (c[i - 1].is_alphanumeric() || c[i - 1] == '_');
    if source_at(c, i, "//") {
        let mut j = i;
        while j < n && c[j] != '\n' {
            j += 1;
        }
        return j;
    }
    if source_at(c, i, "/*") {
        let (mut j, mut depth) = (i + 2, 1);
        while j < n && depth > 0 {
            if source_at(c, j, "/*") {
                depth += 1;
                j += 2;
            } else if source_at(c, j, "*/") {
                depth -= 1;
                j += 2;
            } else {
                j += 1;
            }
        }
        return j;
    }
    // a raw string: r"…", r#"…"#, br…, cr… (`r#type`, a raw name, is not one)
    let r = if c[i] == 'r' {
        Some(i)
    } else if (c[i] == 'b' || c[i] == 'c') && c.get(i + 1) == Some(&'r') {
        Some(i + 1)
    } else {
        None
    };
    if let Some(r) = r.filter(|_| !in_word) {
        let mut h = r + 1;
        while h < n && c[h] == '#' {
            h += 1;
        }
        if h < n && c[h] == '"' {
            let hashes = h - r - 1;
            let mut j = h + 1;
            while j < n {
                if c[j] == '"' && (1..=hashes).all(|k| c.get(j + k) == Some(&'#')) {
                    return j + 1 + hashes;
                }
                j += 1;
            }
            return n;
        }
    }
    // a string: "…", b"…", c"…"
    let q = if c[i] == '"' {
        Some(i)
    } else if (c[i] == 'b' || c[i] == 'c') && c.get(i + 1) == Some(&'"') && !in_word {
        Some(i + 1)
    } else {
        None
    };
    if let Some(q) = q {
        let mut j = q + 1;
        while j < n && c[j] != '"' {
            j += if c[j] == '\\' { 2 } else { 1 };
        }
        return (j + 1).min(n);
    }
    // a char: 'x', '\n', '\'', '\u{…}' (a lifetime, 'a, is not one)
    if c[i] == '\'' {
        if c.get(i + 1) == Some(&'\\') {
            let mut j = i + 3;
            while j < n && c[j] != '\'' {
                j += 1;
            }
            return (j + 1).min(n);
        }
        if c.get(i + 2) == Some(&'\'') {
            return i + 3;
        }
    }
    i
}

/// Whether the text at `at` starts with `s`.
fn starts(c: &[char], at: usize, s: &str) -> bool {
    s.chars().enumerate().all(|(n, ch)| c.get(at + n) == Some(&ch))
}

/// `c` with every character but a line end made a space.
fn spaces(c: &[char]) -> impl Iterator<Item = char> + '_ {
    c.iter().map(|&ch| if ch == '\n' { '\n' } else { ' ' })
}

/// The code with its comments out and the contents of its string and char literals blanked, their quotes kept and its lines
/// kept: so a pattern a comment or a message names is no call. A lifetime (`'a`) is no char literal. The site lists' scans
/// (`file_access.txt`, `raw_tags.txt`) read code so. Pure.
pub fn blank(code: &str) -> String {
    let c: Vec<char> = code.chars().collect();
    let mut out = String::with_capacity(code.len());
    let mut i = 0;
    while i < c.len() {
        if starts(&c, i, "//") {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if starts(&c, i, "/*") {
            let (mut depth, mut j) = (1, i + 2);
            while j < c.len() && depth > 0 {
                if starts(&c, j, "/*") {
                    (depth, j) = (depth + 1, j + 2);
                } else if starts(&c, j, "*/") {
                    (depth, j) = (depth - 1, j + 2);
                } else {
                    j += 1;
                }
            }
            let j = j.min(c.len());
            out.extend(spaces(&c[i..j]));
            i = j;
            continue;
        }
        let after_word = i > 0 && (c[i - 1].is_alphanumeric() || c[i - 1] == '_');
        // A raw string (`r"…"`, `r#"…"#`, `br"…"`).
        if !after_word && (c[i] == 'r' || starts(&c, i, "br")) {
            let open = i + if c[i] == 'b' { 2 } else { 1 };
            let hashes = c[open..].iter().take_while(|&&ch| ch == '#').count();
            if c.get(open + hashes) == Some(&'"') {
                let start = open + hashes + 1;
                let close: String = std::iter::once('"').chain(std::iter::repeat_n('#', hashes)).collect();
                let mut end = start;
                while end < c.len() && !starts(&c, end, &close) {
                    end += 1;
                }
                out.extend(&c[i..start]);
                out.extend(spaces(&c[start..end]));
                out.push_str(&close);
                i = (end + hashes + 1).min(c.len());
                continue;
            }
        }
        // A string (`"…"`, `b"…"`), its escapes heeded.
        if c[i] == '"' || (!after_word && starts(&c, i, "b\"")) {
            let start = i + if c[i] == 'b' { 2 } else { 1 };
            let mut end = start;
            while end < c.len() && c[end] != '"' {
                end += if c[end] == '\\' { 2 } else { 1 };
            }
            let end = end.min(c.len());
            out.extend(&c[i..start]);
            out.extend(spaces(&c[start..end]));
            out.push('"');
            i = end + 1;
            continue;
        }
        // A char literal (`'x'`, `'"'`, `'\n'`, `'\''`, `'\u{2019}'`).
        if c[i] == '\'' {
            let len = if c.get(i + 1) == Some(&'\\') {
                c.get(i + 3..).and_then(|rest| rest.iter().take(10).position(|&ch| ch == '\'')).map(|p| p + 4)
            } else {
                (c.get(i + 2) == Some(&'\'')).then_some(3)
            };
            if let Some(n) = len {
                out.push_str("' '");
                i += n;
                continue;
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests;
