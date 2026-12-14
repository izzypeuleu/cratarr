//! `production`, `test_only` and `declared` by hand vectors (the list of 12-02 and F2b's, kept as they were);
//! `module`, `files` and `walk` on a package of their own.

use std::path::PathBuf;

use super::*;

/// Which predicates mark test code: false in a release build, true in a test one. Any other condition holds in both.
#[test]
fn a_predicate_marks_test_code_where_a_test_build_has_it_and_a_release_build_has_not() {
    let cases: [(&str, bool); 18] = [
        // Production for some build (the rules' wasm module, its device index): not test code.
        ("target_arch = \"wasm32\"", false),
        ("feature = \"wasm-index\"", false),
        ("any(test, feature = \"device\")", false),
        ("any(target_arch = \"wasm32\", all(test, feature = \"wasm-index\"))", false),
        ("test", true),
        ("not(test)", false),
        ("any(test, feature = \"test-utils\")", true),
        ("all(test, unix)", true),
        ("feature = \"test-utils\"", true),
        ("feature = \"ts\"", false),
        ("unix", false),
        ("any(unix, test)", false),
        ("debug_assertions", false),
        ("all(not(test), unix)", false),
        ("any(\n    test,\n    feature = \"test-utils\"\n)", true),
        ("any()", false),
        ("any(test", false),
        ("test, unix", false),
    ];
    for (cfg, test) in cases {
        assert_eq!(test_only(cfg), test, "{cfg}");
    }
}

/// F2b's (kept): a test module whose string holds its own line `}` (literal line breaks) and its own "#[cfg(test)]" is left
/// out to its own closing brace; a raw string's, a char's and comments' braces are text too.
#[test]
fn a_test_module_is_left_out_to_its_own_closing_brace_not_to_a_strings() {
    let src = "fn kept() {}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {\n        let body = \"x\n}\n#[cfg(test)]\ny\";\n        let raw = r#\"{ \"} \"#;\n        let open = '{';\n        let quote = '\"';\n        // }\n        /* } { */\n        assert!(body.contains(\"\\n}\\n\") && !raw.is_empty() && open != quote);\n    }\n}\n\nfn after() {}\n";
    assert_eq!(production(src), "fn kept() {}\n\n\nfn after() {}\n");
}

/// F2b's (kept): each kind of item a gate marks is left out whole, and nothing else: a `use` (the attribute on its own line or
/// before it), a value with braces in it, a value over lines, a fn with `=` in its generics, a method with lifetimes.
#[test]
fn each_kind_of_marked_item_is_left_out_whole_and_nothing_else() {
    let src = "use a::b;\n#[cfg(test)]\nuse c::d;\n#[cfg(test)] use e::f;\nconst KEPT: u8 = 1;\n#[cfg(test)]\nconst S: T = T { a: '}' };\n#[cfg(test)]\nstatic V: Vec<u8> = vec![\n    1,\n];\n#[cfg(test)]\nfn g<I: Iterator<Item = u8>>(i: I) -> usize {\n    i.count()\n}\nimpl X {\n    #[cfg(test)]\n    pub(crate) fn h<'a>(&self, s: &'a str) -> &'a str {\n        s\n    }\n    fn kept(&self) {}\n}";
    assert_eq!(production(src), "use a::b;\nconst KEPT: u8 = 1;\nimpl X {\n    fn kept(&self) {}\n}\n");
}

/// Every gate a test build alone has leaves its item out: `test`, `all(test, …)`, `any(test, …)`, the `test-utils` feature.
/// `not(test)`, `cfg_attr(test, …)` and any other condition are production code, and stay.
#[test]
fn every_test_gate_leaves_its_item_out_and_every_other_condition_stays() {
    let src = "#[cfg(all(test, unix))]\nfn a() {}\n#[cfg(any(test, feature = \"test-utils\"))]\npub fn b() {}\n#[cfg(feature = \"test-utils\")]\nfn c() {}\n#[cfg(not(test))]\nfn d() {}\n#[cfg_attr(test, derive(Debug))]\nstruct E;\n#[cfg(unix)]\nfn f() {}\n#[cfg(feature = \"ts\")]\nfn g() {}\n";
    assert_eq!(production(src), "#[cfg(not(test))]\nfn d() {}\n#[cfg_attr(test, derive(Debug))]\nstruct E;\n#[cfg(unix)]\nfn f() {}\n#[cfg(feature = \"ts\")]\nfn g() {}\n");
}

/// A gate over lines is one gate.
#[test]
fn a_gate_over_lines_is_one_gate() {
    let src = "#[cfg(any(\n    test,\n    feature = \"test-utils\"\n))]\nfn a() {}\nfn b() {}\n";
    assert_eq!(production(src), "fn b() {}\n");
}

/// Gated modules, nested or inside a kept one, go whole; what is around them stays.
#[test]
fn a_gated_module_goes_whole_however_deep() {
    let src = "fn a() {}\n#[cfg(test)]\nmod outer {\n    mod inner {\n        fn t() {}\n    }\n    #[cfg(test)]\n    mod deeper {}\n}\nmod m {\n    fn p() {}\n    #[cfg(test)]\n    mod tests {\n        fn t() {}\n    }\n}\nfn b() {}\n";
    assert_eq!(production(src), "fn a() {}\nmod m {\n    fn p() {}\n}\nfn b() {}\n");
}

/// A gate inside a string, a raw string or a comment is text: nothing goes.
#[test]
fn a_gate_in_a_string_a_raw_string_or_a_comment_is_text() {
    let src = "fn a() {\n    let s = \"\n#[cfg(test)]\nfn t() {}\n\";\n    let r = r#\"\n#[cfg(test)]\n\"#;\n    // #[cfg(test)]\n    /* #[cfg(test)]\n    fn u() {} */\n}\n";
    assert_eq!(production(src), src);
}

/// A gated `impl` block goes whole; another `impl` of the same type stays.
#[test]
fn a_gated_impl_block_goes_whole() {
    let src = "struct S;\n#[cfg(test)]\nimpl S {\n    fn t(&self) {}\n}\nimpl S {\n    fn p(&self) {}\n}\n";
    assert_eq!(production(src), "struct S;\nimpl S {\n    fn p(&self) {}\n}\n");
}

/// A gated `use` of a list goes to its `;`, its braces a list, not a body.
#[test]
fn a_gated_use_of_a_list_goes_to_its_semicolon() {
    let src = "#[cfg(test)]\nuse std::{fmt, io};\nuse std::sync::Arc;\n";
    assert_eq!(production(src), "use std::sync::Arc;\n");
}

/// Members of a body: a gated field (its type's `<…>` holding a comma) goes to its `,`, a gated variant with a body to its
/// own, a last field with no `,` to where its body closes.
#[test]
fn a_gated_field_or_variant_goes_to_its_comma() {
    let src = "struct S {\n    a: u8,\n    #[cfg(test)]\n    b: std::collections::HashMap<String, u8>,\n    c: u8,\n    #[cfg(test)]\n    d: u8\n}\nenum E {\n    A,\n    #[cfg(test)]\n    B { x: u8 },\n    C(u8),\n}\n";
    assert_eq!(production(src), "struct S {\n    a: u8,\n    c: u8,\n}\nenum E {\n    A,\n    C(u8),\n}\n");
}

/// A gated macro's item, and gated statements in a body (a `let`, a macro's call), go each to its own end.
#[test]
fn a_gated_macro_item_and_gated_statements_go_to_their_own_ends() {
    let src = "thread_local! {\n    static K: u8 = 0;\n}\n#[cfg(test)]\nthread_local! {\n    static T: u8 = 0;\n}\nfn f() {\n    #[cfg(test)]\n    let x = 1;\n    #[cfg(test)]\n    assert!(x != 2);\n    let y = 2;\n}\n";
    assert_eq!(production(src), "thread_local! {\n    static K: u8 = 0;\n}\nfn f() {\n    let y = 2;\n}\n");
}

/// A gate before more attributes marks the item after them all; its doc comment, above the gate, stays as text.
#[test]
fn a_gate_before_more_attributes_marks_the_item_after_them() {
    let src = "/// A helper.\n#[cfg(test)]\n#[derive(Debug)]\nstruct H {\n    a: u8,\n}\nfn p() {}\n";
    assert_eq!(production(src), "/// A helper.\nfn p() {}\n");
}

/// A file gated whole (among its inner attributes, before its first item) has no production code; one gated `not(test)` is all
/// production code.
#[test]
fn a_file_gated_whole_has_no_production_code() {
    assert_eq!(production("//! A test file.\n#![cfg(test)]\nfn t() {}\n"), "");
    assert_eq!(production("#![allow(dead_code)]\n#![cfg(any(test, feature = \"test-utils\"))]\nfn t() {}\n"), "");
    assert_eq!(production("#![cfg(not(test))]\nfn p() {}\n"), "#![cfg(not(test))]\nfn p() {}\n");
}

/// CRLF in, `\n` out, a gate read across it (soulseek's check made its own `\r\n` replace before; the helper owns it now).
#[test]
fn line_ends_are_made_newlines_and_gates_read_across_crlf() {
    let src = "fn a() {}\r\n#[cfg(test)]\r\nmod tests {\r\n    fn t() {}\r\n}\r\nfn b() {}\r\n";
    assert_eq!(production(src), "fn a() {}\nfn b() {}\n");
}

/// What a file's code declares from files: each `mod name;`, its `#[path]`, the inline modules it stands in; an inline module
/// is code, and a `mod` in a comment, a string or a word is text.
#[test]
fn a_files_declarations_are_its_mod_lines_with_their_paths_and_inline_modules() {
    let code = "mod a;\npub mod b;\npub(crate) mod c;\n#[path = \"x/y.rs\"]\n#[allow(dead_code)]\nmod d;\nmod e {\n    mod f;\n    fn g() {}\n}\nmod h { }\nlet model = 1; // mod z;\nconst S: &str = \"mod q;\";\nmod i;\n";
    let d = |within: &[&str], name: &str, path: Option<&str>| Declared {
        within: within.iter().map(|w| w.to_string()).collect(),
        name: name.to_string(),
        path: path.map(str::to_string),
    };
    assert_eq!(declared(code), [d(&[], "a", None), d(&[], "b", None), d(&[], "c", None), d(&[], "d", Some("x/y.rs")), d(&["e"], "f", None), d(&[], "i", None)]);
}

/// A package of the test's own: a crate root declaring modules beside it, one under a folder named as its file, one by
/// `#[path]`, one as `name/mod.rs`; a module a test gate declares, a file nothing declares, an integration test and a build's
/// `target` beside them.
fn package(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("cratarr_test_utils_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for dir in ["src/a", "src/b", "src/other", "tests", "target/debug"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    let files: [(&str, &str); 10] = [
        ("Cargo.toml", "[package]\nname = \"p\"\n"),
        ("src/lib.rs", "mod a;\r\n#[cfg(test)]\r\nmod a_tests;\r\nmod b;\r\n#[path = \"other/c_file.rs\"]\r\nmod c;\r\nfn lib() {}\r\n"),
        ("src/a.rs", "mod inner;\nfn a() {}\n"),
        ("src/a/inner.rs", "fn inner() {}"),
        ("src/b/mod.rs", "fn b() {}\n#[cfg(test)]\nmod tests {}\n"),
        ("src/other/c_file.rs", "fn c() {}\n"),
        ("src/a_tests.rs", "fn t() {}\n"),
        ("src/orphan.rs", "fn orphan() {}\n"),
        ("tests/it.rs", "fn it() {}\n"),
        ("target/debug/x.rs", "fn x() {}\n"),
    ];
    for (path, text) in files {
        std::fs::write(root.join(path), text).unwrap();
    }
    root
}

/// A module reads as its file then each module it declares outside a test gate, depth first, in the order declared; what a
/// test gate declares and what nothing declares are no part of it. CRLF made `\n`.
#[test]
fn a_module_reads_as_its_file_then_its_declared_modules_and_nothing_a_test_gate_declares() {
    let root = package("module");
    let read = module(root.join("src/lib.rs"));
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(read.unwrap(), "mod a;\nmod b;\n#[path = \"other/c_file.rs\"]\nmod c;\nfn lib() {}\nmod inner;\nfn a() {}\nfn inner() {}\nfn b() {}\nfn c() {}\n");
}

/// A folder's files of production code are its packages' module trees, whatever their names: a test gate's module, a file
/// nothing declares, an integration test and a build's `target` are not among them. A folder within a package reads that
/// package's files under it. Paths start with the folder as given.
#[test]
fn a_folders_production_files_are_its_module_trees_whatever_their_names() {
    let root = package("files");
    let listed = (files(&root), files(root.join("src/a")), walk(&root));
    std::fs::remove_dir_all(&root).unwrap();
    let names = |paths: Vec<PathBuf>| paths.iter().map(|p| p.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/")).collect::<Vec<_>>();
    assert_eq!(names(listed.0.unwrap()), ["src/a/inner.rs", "src/a.rs", "src/b/mod.rs", "src/lib.rs", "src/other/c_file.rs"]);
    assert_eq!(names(listed.1.unwrap()), ["src/a/inner.rs"]);
    let walked = listed.2.unwrap();
    assert_eq!(walked.iter().map(|(_, code)| code.as_str()).collect::<Vec<_>>(), ["fn inner() {}\n", "mod inner;\nfn a() {}\n", "fn b() {}\n", "mod a;\nmod b;\n#[path = \"other/c_file.rs\"]\nmod c;\nfn lib() {}\n", "fn c() {}\n"]);
}

/// Whether a `cfg_attr`'s condition holds in a release build: its attribute is then production's.
#[test]
fn a_condition_holds_in_release_where_no_test_build_is_needed() {
    for (cfg, holds) in [("test", false), ("not(test)", true), ("unix", true), ("all(not(test), unix)", true), ("feature = \"test-utils\"", false), ("any(", false)] {
        assert_eq!(holds_in_release(cfg), holds, "{cfg}");
    }
}

/// A module under a gate other than a test's is declared (production for some build); a `cfg_attr` path is the module's where
/// its condition holds in a release build, and a test build's path is not.
#[test]
fn a_module_under_another_gate_is_declared_and_a_test_builds_path_is_not_productions() {
    let code = production("#[cfg(any(test, feature = \"device\"))]\nmod device;\n#[cfg(any(target_arch = \"wasm32\", all(test, feature = \"wasm-index\")))]\nmod wasm;\n#[cfg(test)]\nmod device_tests;\n#[cfg_attr(test, path = \"plain_test.rs\")]\nmod plain;\n#[cfg_attr(not(test), path = \"real.rs\")]\nmod named;\n");
    let d = |name: &str, path: Option<&str>| Declared { within: Vec::new(), name: name.to_string(), path: path.map(str::to_string) };
    assert_eq!(declared(&code), [d("device", None), d("wasm", None), d("plain", None), d("named", Some("real.rs"))]);
}

/// What a file includes whole: `include!` of a .rs, as written; a computed one, one in a comment or a string, and an
/// `include_str!` are not.
#[test]
fn a_files_inclusions_are_its_include_macros_of_rs_files() {
    let code = "include!(\"gen.rs\");\ninclude!(concat!(env!(\"OUT_DIR\"), \"/g.rs\"));\n// include!(\"c.rs\");\nconst S: &str = \"include!(\\\"s.rs\\\")\";\nconst T: &str = include_str!(\"t.rs\");\n";
    assert_eq!(included(code), ["gen.rs".to_string()]);
}

/// A manifest's crate roots: `[lib] path`, each `[[bin]] path`, `[package] build` (and `false`), comments aside.
#[test]
fn a_manifests_roots_are_its_lib_and_bin_paths_and_its_build_script() {
    let manifest = "[package]\nname = \"e\" # its name\nbuild = \"tools/build.rs\"\n\n[lib]\npath = \"lib/root.rs\"\n\n[[bin]]\nname = \"tool\"\npath = \"tools/tool.rs\"\n\n[[bin]]\nname = \"other\"\npath = \"tools/other.rs\"\n";
    assert_eq!(roots_of(manifest), Roots { lib: Some("lib/root.rs".into()), bins: vec!["tools/tool.rs".into(), "tools/other.rs".into()], build: Some(Some("tools/build.rs".into())) });
    assert_eq!(roots_of("[package]\nbuild = false\n").build, Some(None));
    assert_eq!(roots_of("[package]\nname = \"x\"\n"), Roots::default());
}

/// The edges together (12-02's): roots from the manifest (a lib path, a bin path, a build script; `src/main.rs`
/// and a `build.rs` it does not name left out); modules under other gates followed; a test build's `cfg_attr` path left out and
/// a release one's followed; a `#[path]` in an inline module from its folder, in a root and in a module of its own; a file two
/// `#[path]` name, read once; a file `include!`d, followed.
#[test]
fn a_packages_production_files_follow_its_manifest_its_gates_and_its_paths() {
    let root = std::env::temp_dir().join(format!("cratarr_test_utils_edges_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for dir in ["lib/inl", "lib/a/inl", "tools", "src"] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    let files: [(&str, &str); 17] = [
        ("Cargo.toml", "[package]\nname = \"e\"\nbuild = \"tools/build.rs\"\n\n[lib]\npath = \"lib/root.rs\"\n\n[[bin]]\nname = \"tool\"\npath = \"tools/tool.rs\"\n"),
        ("lib/root.rs", "#[cfg(feature = \"wasm-index\")]\nmod wasm;\n#[cfg_attr(test, path = \"wasm_test.rs\")]\nmod plain;\n#[cfg_attr(not(test), path = \"real.rs\")]\nmod named;\nmod inl {\n    #[path = \"p.rs\"]\n    mod q;\n}\nmod a;\n#[path = \"shared.rs\"]\nmod s1;\n#[path = \"shared.rs\"]\nmod s2;\ninclude!(\"inc.rs\");\n"),
        ("lib/wasm.rs", "fn wasm() {}\n"),
        ("lib/plain.rs", "fn plain() {}\n"),
        ("lib/wasm_test.rs", "fn wasm_test() {}\n"),
        ("lib/real.rs", "fn real() {}\n"),
        ("lib/named.rs", "fn not_this_one() {}\n"),
        ("lib/inl/p.rs", "fn p() {}\n"),
        ("lib/a.rs", "mod inl {\n    #[path = \"p.rs\"]\n    mod q;\n}\n#[path = \"beside.rs\"]\nmod z;\n"),
        ("lib/a/inl/p.rs", "fn a_p() {}\n"),
        ("lib/beside.rs", "fn beside() {}\n"),
        ("lib/shared.rs", "fn shared() {}\n"),
        ("lib/inc.rs", "fn inc() {}\n"),
        ("tools/tool.rs", "fn main() {}\n"),
        ("tools/build.rs", "fn main() {}\n"),
        ("src/main.rs", "fn not_a_root() {}\n"),
        ("build.rs", "fn not_the_build_script() {}\n"),
    ];
    for (path, text) in files {
        std::fs::write(root.join(path), text).unwrap();
    }
    let (listed, read) = (files_of(&root), module(root.join("lib/root.rs")));
    std::fs::remove_dir_all(&root).unwrap();
    let names: Vec<String> = listed.unwrap().iter().map(|p| p.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/")).collect();
    assert_eq!(names, [
        "lib/a/inl/p.rs", "lib/a.rs", "lib/beside.rs", "lib/inc.rs", "lib/inl/p.rs", "lib/plain.rs", "lib/real.rs", "lib/root.rs", "lib/shared.rs", "lib/wasm.rs", "tools/build.rs", "tools/tool.rs",
    ]);
    let read = read.unwrap();
    assert_eq!(read.matches("fn shared() {}").count(), 1, "a file two paths name, read once");
    assert!(read.contains("fn wasm() {}") && read.contains("fn inc() {}") && !read.contains("fn wasm_test"), "a root by its manifest, its modules beside it:\n{read}");
}

/// `files`, named so beside the test's own `files` array.
fn files_of(root: &std::path::Path) -> std::io::Result<Vec<PathBuf>> {
    files(root)
}

/// A test-only block among a body's statements (0.18.1's hold in `missing_everywhere`): it ends at its own `}`, and the statement
/// after it stays. Red first: the block's head has no words, so it was read as a member and ran on to the next statement's `;`.
#[test]
fn a_bare_test_block_ends_at_its_brace_and_the_next_statement_stays() {
    let src = "fn f() {
    #[cfg(test)]
    {
        a();
    }
    let b = c;
}
";
    assert_eq!(production(src), "fn f() {
    let b = c;
}
");
}
