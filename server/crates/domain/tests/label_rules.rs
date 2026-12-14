//! A label's decisions (cratarr-domain label.rs; SCENARIOS-DC3 LBL, RLB, A1.7), each against its scenarios' rows: which label a
//! source's read ties (RLB.1-.3), what a label's job knows before it asks (A17.1, A17.2), whether a source's list is read at an open
//! (RLB.4), an id found against the one held (A17.3), whether a label is forgotten (LBL.9), a bare key's next number (LBL.5), search's
//! Labels (LBL.3), a record's Go to by reference (LBL.4), and what its labels are by (RLB.3 (a)). The same rows are
//! `tests/vectors/label-rules.json`, for the other readers, written again from here with
//! `CRATARR_RULES_WRITE=1 cargo test -p cratarr-domain --test label_rules -- --ignored write`, only when a rule changes on purpose.

use cratarr_domain::label::*;
use serde_json::{Value, json};

/// RLB.1-.3's rows: (case, what the store finds, the tie).
fn tie_rows() -> Vec<(&'static str, ReadNamed, Tie)> {
    let named = |name: &str| ReadNamed { name: name.to_string(), ..ReadNamed::default() };
    vec![
        ("RLB.1: Macadam Mambo, no label holds mb:lab-mm, none of its name", named("Macadam Mambo"), Tie::Made),
        ("RLB.3 (a): Macadam Mambo, la-305 holds dc:L71", ReadNamed { holder: Some(305), ..named("Macadam Mambo") }, Tie::Holder(305)),
        (
            "RLB.2 (1): Label A by dc:LA, the one Label A holding no Discogs id",
            ReadNamed { of_name: vec![(1, false)], ..named("Label A") },
            Tie::Joins(1),
        ),
        ("PB3: the one label of its name holds another id at that source", ReadNamed { of_name: vec![(1, true)], ..named("Label A") }, Tie::Made),
        ("X8: two labels share the bare name", ReadNamed { of_name: vec![(302, false), (303, false)], ..named("Ninja Tune") }, Tie::Made),
        (
            "RLB.3 (b): Ninja Tune (2) dc:L2, held by la-303, never la-302 by the name",
            ReadNamed { namesake: true, holder: Some(303), of_name: vec![(302, false)], ..named("Ninja Tune") },
            Tie::Holder(303),
        ),
        ("L4: a namesake-marked name no label holds joins none by it", ReadNamed { namesake: true, of_name: vec![(302, false)], ..named("Ninja Tune") }, Tie::Made),
        ("RLB.3 (c): Discogs' Not On Label", named("Not On Label"), Tie::None),
        ("L12: Not On Label (Self-released)", named("Not On Label (Self-released)"), Tie::None),
        ("RLB.3 (c): MusicBrainz's [no label]", named("[no label]"), Tie::None),
        ("no name", named("  "), Tie::None),
    ]
}

#[test]
fn a_reads_label_is_tied_by_its_reference_alone() {
    for (case, given, want) in tie_rows() {
        assert_eq!(tie(&given), want, "{case}");
    }
}

/// A17.1-.2's rows: (case, name, another label here of its bare name, the facts' unmarked ids, a fact marks it, what the job knows).
fn known_rows() -> Vec<(&'static str, &'static str, bool, Vec<u64>, bool, Known)> {
    let k = |facts: Option<u64>, searchable: bool| Known { facts, searchable };
    vec![
        ("A17.1: Leaving Records, dc:L4 in two albums' facts", "Leaving Records", false, vec![4], false, k(Some(4), true)),
        ("RLB.4 (a): Warp, no facts", "Warp", false, vec![], false, k(None, true)),
        ("A17.2 (1): two Discogs ids for one bare name", "Two Ids", false, vec![8001, 8011], false, k(None, true)),
        ("A17.2 (2): namesake-marked (\"Bleep (2)\"): never searched by its name", "Bleep", false, vec![], true, k(None, false)),
        ("A17.2 (4): facts kept before C46, no id", "Blue Note", false, vec![], false, k(None, true)),
        ("A17.2 (6), L11: two labels here of the bare name, one id in the facts", "Orbit", true, vec![8200], false, k(None, false)),
        ("RLB.4 (d): the Orbits, no facts", "Orbit", true, vec![], false, k(None, false)),
    ]
}

#[test]
fn a_labels_job_knows_the_houses_facts_first() {
    for (case, name, shared, ids, marked, want) in known_rows() {
        assert_eq!(known(name, shared, &ids, marked), want, "{case}");
    }
}

/// The open's moment in RLB.4's rows.
const NOW: i64 = 1_800_000_000;

/// RLB.4's rows: (case, where the source's list stands, More asked for it, due).
fn due_rows() -> Vec<(&'static str, ListAt, bool, bool)> {
    let on = ListAt { on: true, ..ListAt::default() };
    let read = |ago: i64, reads_on: bool| ListAt { read_at: Some(NOW - ago), reads_on, ..on.clone() };
    vec![
        ("(c) alice's open: never read", on.clone(), false, true),
        ("(c) carol's open: read a minute ago", read(60, true), false, false),
        ("(c) More: read a minute ago, it reads on", read(60, true), true, true),
        ("More where it reads on no more", read(60, false), true, false),
        ("(e) 31 days on", read(31 * 86_400, false), false, true),
        ("thirty days to the second: still fresh", read(LIST_FRESH, false), false, false),
        ("(e) MusicBrainz off", ListAt { on: false, ..ListAt::default() }, false, false),
        ("being read now", ListAt { reading: true, ..on.clone() }, false, false),
        ("Z8: failed ten minutes ago", ListAt { failed_at: Some(NOW - 600), ..on.clone() }, false, false),
        ("Z8: failed sixteen minutes ago", ListAt { failed_at: Some(NOW - 960), ..on.clone() }, false, true),
    ]
}

#[test]
fn a_sources_list_is_read_at_an_open_where_due() {
    for (case, at, more, want) in due_rows() {
        assert_eq!(due(&at, more, NOW), want, "{case}");
    }
}

/// A17.3's rows: (case, held, found, source, how, what is kept).
fn found_rows() -> Vec<(&'static str, Option<&'static str>, &'static str, &'static str, &'static str, Found)> {
    vec![
        ("RLB.4 (c): Warp holds no Discogs id; the link names dc:L23", None, "23", "discogs", "link", Found::Keep),
        ("the link names the one held", Some("4"), "4", "discogs", "link", Found::Keep),
        ("A17.3: dc:L4 kept meanwhile; the link names dc:L4x", Some("4"), "44", "discogs", "link", Found::Differs { by: "musicbrainz".into() }),
        ("a search names another MusicBrainz id than the one held", Some("mb-a"), "mb-b", "musicbrainz", "search", Found::Differs { by: "musicbrainz".into() }),
    ]
}

#[test]
fn a_labels_kept_id_stays() {
    for (case, held, id, source, how, want) in found_rows() {
        assert_eq!(found(held, id, source, how), want, "{case}");
    }
}

/// LBL.9's rows: (case, born, bare since, tied, protected, forgotten at NOW).
fn forgotten_rows() -> Vec<(&'static str, i64, Option<i64>, bool, bool, bool)> {
    let day = LABEL_GRACE;
    vec![
        ("la-308: kept by nothing, a day on", NOW - 2 * day, None, false, false, true),
        ("made an hour ago", NOW - 3_600, None, false, false, false),
        ("its last tie went an hour ago", NOW - 9 * day, Some(NOW - 3_600), false, false, false),
        ("its last tie went two days ago", NOW - 9 * day, Some(NOW - 2 * day), false, false, true),
        ("a record tied", NOW - 9 * day, None, true, false, false),
        ("a heart names it", NOW - 9 * day, None, false, true, false),
        ("a day to the second", NOW - day, None, false, false, true),
    ]
}

#[test]
fn a_label_kept_by_nothing_is_forgotten_a_day_on() {
    for (case, born, since, tied, protected, want) in forgotten_rows() {
        assert_eq!(forgotten(born, since, tied, protected, NOW), want, "{case}");
    }
}

/// LBL.5's rows: (case, the highest its key ever gave, the highest a label of it holds, the next).
fn number_rows() -> Vec<(&'static str, Option<i64>, Option<i64>, i64)> {
    vec![
        ("a bare key's first", None, None, 1),
        ("la-303 after la-302", Some(1), Some(1), 2),
        ("the step: numbered before the given were kept", None, Some(2), 3),
        ("after a join or a forget: never given again", Some(3), Some(1), 4),
    ]
}

#[test]
fn a_bare_keys_numbers_are_given_once() {
    for (case, given, held, want) in number_rows() {
        assert_eq!(next_number(given, held), want, "{case}");
    }
}

/// LBL.3's labels here: Warp (la-301, two records in the set), the two Ninja Tunes (la-302 with one, la-303 with none tied), and Leaving
/// Records (la-304, one tied, none in the set).
fn here() -> Vec<InSet> {
    let l = |id: i64, name: &str, number: i64, tied: usize, in_set: usize| InSet {
        id,
        name: name.into(),
        key: cratarr_domain::identity::bare_key(name),
        number: Some(number),
        tied,
        in_set,
        wanted: false,
    };
    vec![l(301, "Warp", 1, 2, 2), l(302, "Ninja Tune", 1, 1, 1), l(303, "Ninja Tune", 2, 0, 0), l(304, "Leaving Records", 1, 1, 0)]
}

/// LBL.3's rows: (case, the query, which labels its words find, the rows).
fn search_cases() -> Vec<(&'static str, &'static str, Vec<i64>, Vec<(&'static str, &'static str, &'static str)>)> {
    vec![
        ("\"warp\"", "warp", vec![301], vec![("label:la-301", "Warp", "2 albums")]),
        ("\"warp records\": one bare key", "warp records", vec![], vec![("label:la-301", "Warp", "2 albums")]),
        ("\"ninja\": two of one name, numbered", "ninja", vec![302, 303], vec![("label:la-302", "Ninja Tune (1)", "1 album"), ("label:la-303", "Ninja Tune (2)", "0 albums")]),
        ("\"leaving\": nothing of it in her set", "leaving", vec![304], vec![]),
        ("\"blue note\": no label of it", "blue note", vec![], vec![]),
    ]
}

/// A case's labels, each `wanted` as the query finds it.
fn searched(q: &str, words: &[i64]) -> Vec<InSet> {
    here().into_iter().map(|l| InSet { wanted: wanted(&l.name, q, words.contains(&l.id)), ..l }).collect()
}

fn rows(r: &[Row]) -> Vec<(String, String, String)> {
    r.iter().map(|r| (r.subject.clone(), r.title.clone(), r.sub.clone())).collect()
}

fn want(r: &[(&str, &str, &str)]) -> Vec<(String, String, String)> {
    r.iter().map(|(s, t, u)| (s.to_string(), t.to_string(), u.to_string())).collect()
}

#[test]
fn search_lists_the_labels_in_the_viewers_set() {
    for (case, q, words, then) in search_cases() {
        let shown: Vec<Row> = search_rows(&searched(q, &words)).into_iter().map(|(_, r)| r).collect();
        assert_eq!(rows(&shown), want(&then), "{case}");
    }
}

/// LBL.3's Listed labels: (case, the references the house's facts name that the query finds, the rows).
fn listed_cases() -> Vec<(&'static str, Vec<Listed>, Vec<(&'static str, &'static str, &'static str)>)> {
    let l = |source: &str, id: &str, name: &str, held: bool, in_set: bool| Listed { source: source.into(), id: id.into(), name: name.into(), held, in_set };
    vec![
        ("\"mo wax\": dc:L9, no label holds it", vec![l("discogs", "9", "Mo Wax", false, true)], vec![("label-open:discogs/9", "Mo Wax", "")]),
        ("named by two records' facts: once", vec![l("discogs", "9", "Mo Wax", false, true), l("discogs", "9", "Mo Wax", false, true)], vec![("label-open:discogs/9", "Mo Wax", "")]),
        ("a label here holds it: the label's row stands for it", vec![l("discogs", "23", "Warp", true, true)], vec![]),
        ("its record not in her set", vec![l("musicbrainz", "mb-mw", "Mo Wax", false, false)], vec![]),
    ]
}

#[test]
fn search_lists_what_the_houses_facts_name_by_reference() {
    for (case, listed, then) in listed_cases() {
        assert_eq!(rows(&listed_rows(&listed)), want(&then), "{case}");
    }
}

/// LBL.4's rows: (case, the record's kept facts' labels, its tied labels, the Go to's by reference).
fn go_cases() -> Vec<(&'static str, Vec<FactLabel>, Vec<(i64, &'static str)>, Vec<(&'static str, &'static str, &'static str)>)> {
    let f = |source: &str, id: &str, name: &str, holder: Option<i64>| FactLabel { source: source.into(), id: id.into(), name: name.into(), holder };
    vec![
        ("al-331: Discogs' Warp Records dc:L23, held by la-301, tied", vec![f("discogs", "23", "Warp Records", Some(301))], vec![(301, "Warp")], vec![]),
        ("Warp Records no label holds, Warp tied: one label by bare key", vec![f("discogs", "23", "Warp Records", None)], vec![(301, "Warp")], vec![]),
        ("al-361: Mo Wax dc:L9, no row", vec![f("discogs", "9", "Mo Wax", None)], vec![], vec![("discogs", "9", "Mo Wax")]),
        (
            "Mo Wax at Discogs and at MusicBrainz: one Go to",
            vec![f("discogs", "9", "Mo Wax", None), f("musicbrainz", "mb-mw", "Mo Wax", None)],
            vec![],
            vec![("discogs", "9", "Mo Wax")],
        ),
        ("al-351: Not On Label", vec![f("discogs", "1818", "Not On Label", None)], vec![], vec![]),
        ("a label holding the reference tied under another name", vec![f("musicbrainz", "mb-x", "Exotic", Some(7))], vec![(7, "Other Name")], vec![]),
    ]
}

#[test]
fn a_records_go_to_opens_a_label_by_its_reference() {
    for (case, facts, tied, then) in go_cases() {
        let tied: Vec<(i64, String)> = tied.into_iter().map(|(id, name)| (id, name.to_string())).collect();
        let then: Vec<(String, String, String)> = then.into_iter().map(|(s, i, n)| (s.into(), i.into(), n.into())).collect();
        assert_eq!(go_by_reference(&facts, &tied), then, "{case}");
    }
}

/// RLB.3 (a)'s rows: (case, the ties' ways, what the labels are by).
fn by_rows() -> Vec<(&'static str, Vec<&'static str>, Vec<&'static str>)> {
    vec![
        ("RLB.3 (a): one tie both answers name", vec!["musicbrainz,discogs"], vec!["discogs", "musicbrainz"]),
        ("its files' and a listing's", vec!["files", "listing", "files"], vec!["files", "listing"]),
        ("no tie", vec![], vec![]),
    ]
}

#[test]
fn a_records_labels_say_what_they_are_by() {
    for (case, hows, then) in by_rows() {
        let hows: Vec<String> = hows.into_iter().map(str::to_string).collect();
        assert_eq!(labels_by(&hows), then, "{case}");
    }
}

/// LBL.7's rows (its Never: by a name, a Listed label): (case, asked, where the label stands, what is kept or the refusal's words).
fn out_rows() -> Vec<(&'static str, &'static str, Stands, Result<i64, &'static str>)> {
    vec![
        ("LBL.7: bob puts Warp out from its sheet", "la-301", Stands::Known, Ok(301)),
        ("MATCH.8 (e): la-306, joined into la-301, put out: the label it went into", "la-306", Stands::Merged { into: 301 }, Ok(301)),
        ("LBL.7's Never: a label's name", "Warp", Stands::Known, Err(said::NO_ID)),
        ("LBL.2's Never: a Listed label, its reference only (no id yet)", "label-open:discogs/23", Stands::Known, Err(said::NO_ID)),
        ("LBL.9: a forgotten label", "la-308", Stands::Gone, Err(said::GONE)),
        ("no id", "la-", Stands::Known, Err(said::NO_ID)),
    ]
}

#[test]
fn a_label_is_put_out_by_its_id_alone() {
    for (case, asked, stands, want) in out_rows() {
        assert_eq!(put_out(asked, stands), want, "{case}");
    }
}

/// MATCH.8 (e), LBL.8 (c)'s rows (0087): (case, the joined label's, the remaining one's, what the account keeps after).
fn join_rows() -> Vec<(&'static str, Kept, Kept, Kept)> {
    let k = |heart: Option<i64>, out: Option<i64>| Kept { heart, out };
    vec![
        ("LBL.8 (c): carol's heart and Out entry on la-306 alone move to la-301", k(Some(10), Some(11)), k(None, None), k(Some(10), Some(11))),
        ("her heart on both: the union, its stamp the later", k(Some(30), None), k(Some(20), None), k(Some(30), None)),
        ("the later on the one remaining", k(Some(20), None), k(Some(30), None), k(Some(30), None)),
        ("out on both: the remaining one's entry stays", k(None, Some(5)), k(None, Some(9)), k(None, Some(9))),
        ("out on the remaining one alone", k(None, None), k(Some(3), Some(4)), k(Some(3), Some(4))),
        ("nothing kept of either", k(None, None), k(None, None), k(None, None)),
    ]
}

#[test]
fn a_label_join_carries_each_accounts_heart_and_out() {
    for (case, from, into, want) in join_rows() {
        assert_eq!(joined(from, into), want, "{case}");
    }
}

/// UPG.10's rows: (case, the labels of the word's bare key, the condition's value, a kept item's or an address's one label).
fn word_rows() -> Vec<(&'static str, Vec<i64>, Word, Option<i64>)> {
    vec![
        ("\"Warp Records\": la-301 by its bare key", vec![301], Word::Labels(vec![301]), Some(301)),
        ("\"Ninja Tune\": both la-302 and la-303", vec![302, 303], Word::Labels(vec![302, 303]), None),
        ("\"Mo Wax\": no label row (dc:L9 in the facts): by name, none made", vec![], Word::Name, None),
        ("\"Blue Note\": no row, no id: by name", vec![], Word::Name, None),
    ]
}

#[test]
fn label_words_resolve_by_their_bare_key() {
    for (case, of_key, condition, item) in word_rows() {
        assert_eq!((word(&of_key), one_label(&of_key)), (condition, item), "{case}");
    }
}

/// Every rule's rows as the shared cases: what is given and the rule's answer.
fn vectors() -> Value {
    let case = |case: &str, given: Value, answer: Value| json!({ "case": case, "given": given, "answer": answer });
    json!({
        "about": "A label's decisions, each one rule (cratarr-domain label.rs; SCENARIOS-DC3 LBL.3, LBL.4, LBL.5, LBL.7, LBL.8, LBL.9, MATCH.8 (e), UPG.10, RLB.1-.4, A17.1-.3): what is given (`given`) and the rule's answer (`answer`). `now` is 1800000000. Written by `CRATARR_RULES_WRITE=1 cargo test -p cratarr-domain --test label_rules -- --ignored write`, only when a rule changes on purpose.",
        "now": NOW,
        "tie": tie_rows().into_iter().map(|(c, g, _)| case(c, json!(g), json!(tie(&g)))).collect::<Vec<_>>(),
        "known": known_rows().into_iter().map(|(c, name, shared, ids, marked, _)| case(c, json!({ "name": name, "shared": shared, "ids": ids, "marked": marked }), json!(known(name, shared, &ids, marked)))).collect::<Vec<_>>(),
        "due": due_rows().into_iter().map(|(c, at, more, _)| case(c, json!({ "list": at, "more": more }), json!(due(&at, more, NOW)))).collect::<Vec<_>>(),
        "found": found_rows().into_iter().map(|(c, held, id, source, how, _)| case(c, json!({ "held": held, "found": id, "source": source, "how": how }), json!(found(held, id, source, how)))).collect::<Vec<_>>(),
        "forgotten": forgotten_rows().into_iter().map(|(c, born, since, tied, protected, _)| case(c, json!({ "born": born, "bare_since": since, "tied": tied, "protected": protected }), json!(forgotten(born, since, tied, protected, NOW)))).collect::<Vec<_>>(),
        "next_number": number_rows().into_iter().map(|(c, given, held, _)| case(c, json!({ "given": given, "held": held }), json!(next_number(given, held)))).collect::<Vec<_>>(),
        "search_rows": search_cases().into_iter().map(|(c, q, words, _)| { let l = searched(q, &words); case(c, json!({ "q": q, "labels": l }), json!(search_rows(&l))) }).collect::<Vec<_>>(),
        "listed_rows": listed_cases().into_iter().map(|(c, l, _)| case(c, json!(l), json!(listed_rows(&l)))).collect::<Vec<_>>(),
        "go_by_reference": go_cases().into_iter().map(|(c, facts, tied, _)| { let tied: Vec<(i64, String)> = tied.into_iter().map(|(i, n)| (i, n.to_string())).collect(); case(c, json!({ "facts": facts, "tied": tied }), json!(go_by_reference(&facts, &tied))) }).collect::<Vec<_>>(),
        "put_out": out_rows().into_iter().map(|(c, asked, stands, _)| case(c, json!({ "asked": asked, "stands": stands }), json!(put_out(asked, stands)))).collect::<Vec<_>>(),
        "joined": join_rows().into_iter().map(|(c, from, into, _)| case(c, json!({ "from": from, "into": into }), json!(joined(from, into)))).collect::<Vec<_>>(),
        "word": word_rows().into_iter().map(|(c, of_key, _, _)| case(c, json!(of_key), json!({ "condition": word(&of_key), "one_label": one_label(&of_key) }))).collect::<Vec<_>>(),
        "labels_by": by_rows().into_iter().map(|(c, hows, _)| { let hows: Vec<String> = hows.into_iter().map(str::to_string).collect(); case(c, json!(hows), json!(labels_by(&hows))) }).collect::<Vec<_>>(),
    })
}

const VECTORS: &str = include_str!("vectors/label-rules.json");

/// The shared cases are the rules' answers: a rule changed without its vectors written again fails here.
#[test]
fn the_vectors_are_the_rules_answers() {
    let kept: Value = serde_json::from_str(VECTORS).expect("tests/vectors/label-rules.json reads");
    assert_eq!(kept, vectors(), "tests/vectors/label-rules.json is not what the rules answer: write it again, on purpose");
}

#[test]
#[ignore = "writes the vectors: only when a rule changes on purpose"]
fn write() {
    if std::env::var("CRATARR_RULES_WRITE").as_deref() != Ok("1") {
        return;
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/vectors/label-rules.json");
    std::fs::write(path, serde_json::to_string_pretty(&vectors()).unwrap() + "\n").unwrap();
}
