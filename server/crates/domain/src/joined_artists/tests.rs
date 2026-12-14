use super::*;

const NONE: Backed = Backed { id_in_files: false, source_tied: false, own_records: false };

fn kept<'a>(values: &[(&'a str, Backed)]) -> Vec<&'a str> {
    artists_kept(values)
}

/// JA.1: the joined value no source backs is dropped; the record is by the two.
#[test]
fn an_unbacked_join_is_dropped() {
    assert_eq!(kept(&[("Susumu Yokota", NONE), ("Rothko", NONE), ("Susumu Yokota & Rothko", NONE)]), ["Susumu Yokota", "Rothko"]);
}

/// JA.2: backed by an id in the files, a tied source's artist, or records of its own: kept, with the two.
#[test]
fn a_backed_join_stays() {
    for (what, b) in [
        ("an id in the files", Backed { id_in_files: true, ..NONE }),
        ("a tied source's artist", Backed { source_tied: true, ..NONE }),
        ("records of its own", Backed { own_records: true, ..NONE }),
    ] {
        assert_eq!(kept(&[("Paul Simon", NONE), ("Art Garfunkel", NONE), ("Simon & Garfunkel", b)]).len(), 3, "{what}: Simon & Garfunkel is no join");
        assert_eq!(kept(&[("Susumu Yokota", NONE), ("Rothko", NONE), ("Susumu Yokota & Rothko", b)]), ["Susumu Yokota", "Rothko", "Susumu Yokota & Rothko"], "{what}");
    }
}

/// JA.3: the joins' vectors: (what, value, others) → a join.
#[test]
fn what_a_join_is() {
    let cases: [(&str, &str, &[&str], bool); 14] = [
        ("&", "Susumu Yokota & Rothko", &["Susumu Yokota", "Rothko"], true),
        ("in reverse order", "Rothko & Susumu Yokota", &["Susumu Yokota", "Rothko"], true),
        ("and, another case and spaces", "susumu yokota  AND rothko", &["Susumu Yokota", "Rothko"], true),
        ("x", "Rothko x Susumu Yokota", &["Susumu Yokota", "Rothko"], true),
        ("feat.", "Rothko feat. Susumu Yokota", &["Susumu Yokota", "Rothko"], true),
        ("comma-joined three", "A Name, B Name & C Name", &["A Name", "B Name", "C Name"], true),
        ("a comma with no space", "A Name,B Name", &["A Name", "B Name"], true),
        ("a name holding a joiner itself", "Malcolm X & Rothko", &["Malcolm X", "Rothko"], true),
        ("two of three others, not all", "A Name & B Name", &["A Name", "B Name", "C Name"], true),
        ("adds a name not among the others", "Susumu Yokota & Rothko & Someone", &["Susumu Yokota", "Rothko"], false),
        ("one of the others, not joined", "Rothko", &["Susumu Yokota", "Rothko"], false),
        ("the same one twice", "Rothko & Rothko", &["Susumu Yokota", "Rothko"], false),
        ("a partial match", "Susumu & Rothko", &["Susumu Yokota", "Rothko"], false),
        ("another joiner", "Susumu Yokota / Rothko", &["Susumu Yokota", "Rothko"], false),
    ];
    for (what, value, others, want) in cases {
        assert_eq!(is_join(value, others), want, "{what}");
    }
}

/// JA.3, JA.4: a value equal to one of the others, and a value adding a name, stay; nothing else is dropped.
#[test]
fn nothing_but_the_unbacked_join_is_dropped() {
    assert_eq!(kept(&[("Rothko", NONE), ("Rothko", NONE)]), ["Rothko", "Rothko"], "a value equal to another is not this rule's");
    assert_eq!(
        kept(&[("Susumu Yokota", NONE), ("Rothko", NONE), ("Susumu Yokota & Rothko & Someone", NONE)]),
        ["Susumu Yokota", "Rothko", "Susumu Yokota & Rothko & Someone"]
    );
    assert_eq!(kept(&[("Simon & Garfunkel", NONE)]), ["Simon & Garfunkel"], "alone, never cut on \"&\"");
    assert_eq!(
        kept(&[("A Name", NONE), ("B Name", NONE), ("C Name", NONE), ("A Name, B Name & C Name", NONE), ("B Name & A Name", NONE)]),
        ["A Name", "B Name", "C Name"],
        "every unbacked join dropped, the others kept in their order"
    );
    assert_eq!(kept(&[("A Name", NONE), ("B Name", NONE), ("C Name", NONE), ("A Name & B Name", NONE)]), ["A Name", "B Name", "C Name"], "a join of two of the three");
}
