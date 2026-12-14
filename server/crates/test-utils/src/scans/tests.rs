//! `readers` by hand vectors: the reader calls found, each named by the function enclosing it.

use super::*;

#[test]
fn a_reader_call_names_the_function_it_stands_in() {
    let text = "\
#[test]
fn routes_are_listed() {
    let src = cratarr_test_utils::code::production(include_str!(\"api.rs\"));
    assert!(src.contains(\"x\"));
}

fn loops_text() -> &'static str {
    cratarr_test_utils::code::file(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/src/start.rs\")).unwrap().leak()
}
";
    assert_eq!(readers(text), vec!["routes_are_listed".to_string(), "loops_text".to_string()]);
}

#[test]
fn every_reader_counts_and_a_pure_one_does_not() {
    for r in READERS {
        let text = format!("fn t() {{\n    let x = cratarr_test_utils::code::{r}(\"p\");\n}}\n");
        assert_eq!(readers(&text), vec!["t".to_string()], "{r}");
    }
    let pure = "fn t() {\n    let d = cratarr_test_utils::code::declared(&s);\n    let b = code::blank(&s);\n}\n";
    assert!(readers(pure).is_empty(), "declared and blank read no file");
}

#[test]
fn a_nested_function_ended_leaves_the_call_to_the_one_around_it() {
    let text = "\
mod tests {
    #[test]
    fn outer() {
        fn inner() -> u8 {
            1
        }
        let s = code::walk(\"src\");
    }
}
";
    assert_eq!(readers(text), vec!["outer".to_string()]);
}

#[test]
fn a_call_in_a_comment_or_twice_in_one_function_counts_once_or_not_at_all() {
    let text = "\
// code::walk(\"src\") in a comment
pub(crate) fn sources() -> Vec<String> {
    /// code::file(\"x\") in a doc comment
    let a = code::file(\"a.rs\");
    let b = code::file(\"b.rs\");
    vec![a, b]
}
";
    assert_eq!(readers(text), vec!["sources".to_string()]);
}

#[test]
fn a_call_outside_any_function_is_an_item() {
    let text = "static ALL: LazyLock<String> = LazyLock::new(|| code::whole(\"x.rs\").unwrap());\n";
    assert_eq!(readers(text), vec!["<item>".to_string()]);
}
