use super::*;

fn mb(kind: &str, direction: &str, id: &str, name: &str, ended: bool) -> MbRelation {
    MbRelation { kind: kind.into(), direction: direction.into(), id: id.into(), name: name.into(), ended }
}

fn found(kind: Kind, source: &str, id: Option<&str>, name: &str, namesake: bool, past: bool) -> Found {
    Found { kind, source: source.into(), id: id.map(str::to_string), name: name.into(), namesake, past }
}

fn person(id: Option<u64>, name: &str, active: bool) -> DcPerson {
    let (name, namesake) = discogs_name(name);
    DcPerson { id, name, namesake, active }
}

/// REL.1 (T-DC3-5): each source's answer read by kind. MusicBrainz: "member of band" either way a group membership (`past` where it
/// ended), "collaboration" too (the collaboration is the group), "is person" a performance name, its aliases aliases (its own name
/// not), "supporting musician", "subgroup" and "tribute" none. Discogs: members and groups memberships (`past` where not active), its
/// aliases performance names by their Discogs ids, its name variations aliases, a "(n)" kept as `namesake` beside the clean name, one
/// with no id none. Never a Discogs alias folded into the names; never a member's, group's or alias's id dropped; never a "(n)"
/// dropped. Red first: the stub reads none.
#[test]
fn relations_are_read_by_kind() {
    let mb_cases: Vec<(MbRelation, Vec<Found>, &str)> = vec![
        (mb("member of band", "backward", "jh", "Jimi Hendrix", false), vec![found(Kind::Member, "musicbrainz", Some("jh"), "Jimi Hendrix", false, false)], "a member of the group asked about"),
        (mb("member of band", "backward", "mm", "Mitch Mitchell", true), vec![found(Kind::Member, "musicbrainz", Some("mm"), "Mitch Mitchell", false, true)], "an ended membership: past"),
        (mb("member of band", "forward", "jhe", "The Jimi Hendrix Experience", false), vec![found(Kind::MemberOf, "musicbrainz", Some("jhe"), "The Jimi Hendrix Experience", false, false)], "the person asked about in a group"),
        (mb("collaboration", "forward", "cnf", "Carlos Niño & Friends", false), vec![found(Kind::MemberOf, "musicbrainz", Some("cnf"), "Carlos Niño & Friends", false, false)], "a collaboration is the group"),
        (mb("collaboration", "backward", "cn", "Carlos Niño", false), vec![found(Kind::Member, "musicbrainz", Some("cn"), "Carlos Niño", false, false)], "the collaboration asked about: its member"),
        (mb("is person", "forward", "rdj", "Richard D. James", false), vec![found(Kind::PerformanceName, "musicbrainz", Some("rdj"), "Richard D. James", false, false)], "is person: a performance name"),
        (mb("is person", "backward", "afx", "AFX", false), vec![found(Kind::PerformanceName, "musicbrainz", Some("afx"), "AFX", false, false)], "either way"),
        (mb("supporting musician", "backward", "x", "Session Player", false), vec![], "supporting musician: none"),
        (mb("vocal supporting musician", "forward", "x", "Session Singer", false), vec![], "vocal supporting musician: none"),
        (mb("subgroup", "forward", "x", "A Subgroup", false), vec![], "subgroup: none"),
        (mb("tribute", "forward", "x", "A Tribute", false), vec![], "tribute: none"),
        (mb("member of band", "backward", "", "No Id", false), vec![], "no id: none (never kept by a name)"),
    ];
    for (relation, want, case) in mb_cases {
        assert_eq!(from_musicbrainz("The Jimi Hendrix Experience", &[relation], &[]), want, "MusicBrainz: {case}");
    }
    let aliases = from_musicbrainz("Caribou", &[], &["Dan Snaith".into(), "caribou".into(), "Manitoba".into(), "Dan Snaith".into()]);
    assert_eq!(
        aliases,
        vec![found(Kind::Alias, "musicbrainz", None, "Dan Snaith", false, false), found(Kind::Alias, "musicbrainz", None, "Manitoba", false, false)],
        "MusicBrainz's aliases, once each, its own name not"
    );
    assert_eq!(aliases[0].reference(), "name:dan snaith", "an alias kept by its name's key");
    assert_eq!(found(Kind::Member, "discogs", Some("101"), "Carlos Niño", false, false).reference(), "discogs:101", "another artist by its id at its source");

    let marked = ("Carlos Niño (2)", ("Carlos Niño".to_string(), true));
    for (name, want) in [marked, ("Carlos Niño", ("Carlos Niño".to_string(), false)), ("Studio (3)", ("Studio".to_string(), true)), ("(2)", ("(2)".to_string(), false)), ("Room (B)", ("Room (B)".to_string(), false))] {
        assert_eq!(discogs_name(name), want, "Discogs' mark: {name}");
    }
    let group = DcArtist {
        name: "The Jimi Hendrix Experience".into(),
        aliases: vec![],
        variations: vec!["Jimi Hendrix Experience".into(), "The Jimi Hendrix Experience".into()],
        members: vec![person(Some(201), "Jimi Hendrix", true), person(Some(203), "Mitch Mitchell", false), person(None, "Nobody Listed", true)],
        groups: vec![],
    };
    assert_eq!(
        from_discogs(&group),
        vec![
            found(Kind::Member, "discogs", Some("201"), "Jimi Hendrix", false, false),
            found(Kind::Member, "discogs", Some("203"), "Mitch Mitchell", false, true),
            found(Kind::Alias, "discogs", None, "Jimi Hendrix Experience", false, false),
        ],
        "Discogs' members by id (past where not active), its name variations aliases but its own name, one with no id none"
    );
    let aphex = DcArtist {
        name: "Aphex Twin".into(),
        aliases: vec![person(Some(332), "AFX", true), person(Some(333), "Polygon Window", true)],
        variations: vec![],
        members: vec![],
        groups: vec![person(Some(105), "Carlos Niño & Friends", true), person(Some(106), "Some Band (2)", false)],
    };
    assert_eq!(
        from_discogs(&aphex),
        vec![
            found(Kind::MemberOf, "discogs", Some("105"), "Carlos Niño & Friends", false, false),
            found(Kind::MemberOf, "discogs", Some("106"), "Some Band", true, true),
            found(Kind::PerformanceName, "discogs", Some("332"), "AFX", false, false),
            found(Kind::PerformanceName, "discogs", Some("333"), "Polygon Window", false, false),
        ],
        "Discogs' groups memberships (the mark kept), its aliases performance names by their ids, never folded into its names"
    );
}

fn kept(kind: Kind, reference: &str, name: &str, past: bool) -> Kept {
    Kept { kind, reference: reference.into(), name: name.into(), namesake: false, past }
}

/// REL.2's keeping: one source's new answer against what it said before: the same answer changes nothing (nothing logged, no flapping);
/// a member it no longer lists goes; one new comes; an ended membership changes; a relation given twice in one answer is one.
#[test]
fn a_sources_answer_changes_only_what_it_changed() {
    let before = vec![kept(Kind::Member, "musicbrainz:jh", "Jimi Hendrix", false), kept(Kind::Member, "musicbrainz:mm", "Mitch Mitchell", false)];
    let jh = found(Kind::Member, "musicbrainz", Some("jh"), "Jimi Hendrix", false, false);
    let mm = found(Kind::Member, "musicbrainz", Some("mm"), "Mitch Mitchell", false, false);
    let nr = found(Kind::Member, "musicbrainz", Some("nr"), "Noel Redding", false, false);
    let cases: Vec<(Vec<Found>, Diff, &str)> = vec![
        (vec![jh.clone(), mm.clone()], Diff::default(), "the same answer: nothing"),
        (vec![mm.clone(), jh.clone(), jh.clone()], Diff::default(), "another order, one given twice: nothing"),
        (vec![jh.clone()], Diff { gone: vec![(Kind::Member, "musicbrainz:mm".into())], ..Diff::default() }, "Mitch Mitchell no longer listed: his goes"),
        (vec![jh.clone(), mm.clone(), nr.clone()], Diff { new: vec![nr.clone()], ..Diff::default() }, "Noel Redding new"),
        (vec![jh.clone(), Found { past: true, ..mm.clone() }], Diff { changed: vec![Found { past: true, ..mm.clone() }], ..Diff::default() }, "an ended membership changes"),
        (vec![], Diff { gone: vec![(Kind::Member, "musicbrainz:jh".into()), (Kind::Member, "musicbrainz:mm".into())], ..Diff::default() }, "asked, none: every one goes"),
    ];
    for (answer, want, case) in cases {
        assert_eq!(diff(&before, &answer), want, "{case}");
    }
}

fn row(kind: Kind, reference: &str, name: &str, source: &str) -> Row {
    Row { kind, reference: reference.into(), name: name.into(), namesake: false, past: false, source: source.into() }
}

fn here(id: i64, name: &str, refs: &[(&str, &str)]) -> Here {
    Here { id, name: name.into(), refs: refs.iter().map(|(s, v)| Held::new(s, v)).collect() }
}

fn view(kind: &str, artist: Option<&str>, listed: Option<(&str, &str)>, name: &str, past: bool, by: &[&str]) -> FactView<RelatedArtist> {
    FactView {
        value: RelatedArtist { kind: kind.into(), artist: artist.map(str::to_string), source: listed.map(|l| l.0.to_string()), id: listed.map(|l| l.1.to_string()), name: name.into(), past, had: false },
        by: by.iter().map(|b| b.to_string()).collect(),
        versions: Vec::new(),
    }
}

/// REL.2, REL.3, REL.6: the relations a view shows, resolved against the artists here. The Experience's members: Jimi Hendrix by
/// MusicBrainz's id `ar-201` holds and by Discogs' `dc:1001` resolving to the one "Jimi Hendrix" here holding no Discogs id: one
/// relation by both; Noel Redding one chip per source, never joined by his name; Mitch Mitchell ended by both. Carlos Niño & Friends'
/// "Carlos Niño" (`dc:101`) is `ar-301` by his one name, unsaved; with a second "Carlos Niño" here, Listed; Discogs' "Carlos Niño (2)",
/// Listed. Aliases never shown. Aphex Twin's "Also as": AFX here by its id, Polygon Window and Richard D. James Listed. Red first: the
/// stub shows none.
#[test]
fn a_relation_is_the_artist_here_who_holds_its_reference() {
    let jh = here(201, "Jimi Hendrix", &[("musicbrainz", "jh")]);
    let rows = vec![
        row(Kind::Member, "musicbrainz:jh", "Jimi Hendrix", "musicbrainz"),
        row(Kind::Member, "discogs:1001", "Jimi Hendrix", "discogs"),
        row(Kind::Member, "musicbrainz:nr", "Noel Redding", "musicbrainz"),
        row(Kind::Member, "discogs:1002", "Noel Redding", "discogs"),
        Row { past: true, ..row(Kind::Member, "musicbrainz:mm", "Mitch Mitchell", "musicbrainz") },
        Row { past: true, ..row(Kind::Member, "discogs:1003", "Mitch Mitchell", "discogs") },
        row(Kind::Alias, "name:jimi hendrix experience", "Jimi Hendrix Experience", "musicbrainz"),
    ];
    assert_eq!(
        shown(&rows, std::slice::from_ref(&jh)),
        vec![
            view("member", Some("ar-201"), None, "Jimi Hendrix", false, &["musicbrainz", "discogs"]),
            view("member", None, Some(("musicbrainz", "mm")), "Mitch Mitchell", true, &["musicbrainz"]),
            view("member", None, Some(("discogs", "1003")), "Mitch Mitchell", true, &["discogs"]),
            view("member", None, Some(("musicbrainz", "nr")), "Noel Redding", false, &["musicbrainz"]),
            view("member", None, Some(("discogs", "1002")), "Noel Redding", false, &["discogs"]),
        ],
        "REL.2: one relation for the member both sources name, one chip per source for the rest, no alias"
    );
    let friends = vec![row(Kind::Member, "discogs:101", "Carlos Niño", "discogs"), row(Kind::Member, "discogs:106", "Dexter Story", "discogs")];
    let cn = here(301, "Carlos Niño", &[]);
    assert_eq!(
        shown(&friends, std::slice::from_ref(&cn)),
        vec![view("member", Some("ar-301"), None, "Carlos Niño", false, &["discogs"]), view("member", None, Some(("discogs", "106")), "Dexter Story", false, &["discogs"])],
        "REL.3: the one Carlos Niño here, holding no Discogs id"
    );
    assert_eq!(
        shown(&friends, &[cn.clone(), here(306, "Carlos Niño", &[])])[0],
        view("member", None, Some(("discogs", "101")), "Carlos Niño", false, &["discogs"]),
        "REL.3: two of the name, Listed (X8)"
    );
    assert_eq!(
        shown(&friends, &[here(301, "Carlos Niño", &[("discogs", "999")])])[0],
        view("member", None, Some(("discogs", "101")), "Carlos Niño", false, &["discogs"]),
        "REL.3: the one of the name holding another Discogs id is a namesake, Listed"
    );
    let marked = vec![Row { namesake: true, ..row(Kind::Member, "discogs:102", "Carlos Niño", "discogs") }];
    assert_eq!(shown(&marked, std::slice::from_ref(&cn))[0], view("member", None, Some(("discogs", "102")), "Carlos Niño", false, &["discogs"]), "REL.3: Discogs' \"(2)\", Listed (A1.8, strict)");
    let aphex = vec![
        row(Kind::PerformanceName, "discogs:332", "AFX", "discogs"),
        row(Kind::PerformanceName, "musicbrainz:afx", "AFX", "musicbrainz"),
        row(Kind::PerformanceName, "discogs:333", "Polygon Window", "discogs"),
        row(Kind::PerformanceName, "musicbrainz:rdj", "Richard D. James", "musicbrainz"),
        row(Kind::MemberOf, "discogs:900", "The Tuss", "discogs"),
    ];
    assert_eq!(
        shown(&aphex, &[here(332, "AFX", &[("musicbrainz", "afx")])]),
        vec![
            view("member_of", None, Some(("discogs", "900")), "The Tuss", false, &["discogs"]),
            view("performance_name", Some("ar-332"), None, "AFX", false, &["musicbrainz", "discogs"]),
            view("performance_name", None, Some(("discogs", "333")), "Polygon Window", false, &["discogs"]),
            view("performance_name", None, Some(("musicbrainz", "rdj")), "Richard D. James", false, &["musicbrainz"]),
        ],
        "REL.6: In, then Also as; AFX here by its id, the others Listed"
    );
}

fn near(keys: &[&str], score: f64, plays: bool) -> Near {
    Near { keys: keys.iter().map(|k| k.to_string()).collect(), score, plays }
}

/// MATCH.8 (f)'s related half: an artist holding `mb:261` and `mb:262` has one list of related artists. "Tides" in both lists (by its
/// MusicBrainz id) once; "Shore" here by `ar-5` in one list and by its id in the other, once; the artist's own other id (`mb:262` in
/// `mb:261`'s list) not at all; those that play first, then the most related. Red first: the stub keeps none.
#[test]
fn an_artists_ids_give_one_related_list() {
    let first = vec![near(&["mb:tides"], 0.9, false), near(&["mb:262"], 1.0, false), near(&["mb:wake"], 0.5, true)];
    let second = vec![near(&["mb:tides"], 0.95, false), near(&["mb:shore", "ar-5"], 0.4, true), near(&["mb:low"], 0.7, false)];
    let third = vec![near(&["ar-5"], 0.3, true)];
    let own = vec!["mb:261".to_string(), "mb:262".to_string(), "ar-261".to_string()];
    assert_eq!(one_list(&[first, second, third], &own), vec![(0, 2), (1, 1), (0, 0), (1, 2)], "one list, none twice, none of its own; those that play first");
    assert_eq!(one_list(&[], &own), Vec::<(usize, usize)>::new());
}

/// The relation chips' brightness (the owner, 2026-12-07, for 0.18.11; Mantaray's member Susumu Yokota): an artist here with records
/// in the library had; here without records not; not here not.
#[test]
fn a_relation_is_had_only_by_an_artist_here_with_records() {
    let shown = vec![
        view("member", Some("ar-12"), None, "Susumu Yokota", false, &["musicbrainz"]),
        view("member", Some("ar-40"), None, "Here Without Records", false, &["musicbrainz"]),
        view("member", None, Some(("musicbrainz", "0f2c")), "Not Here", false, &["musicbrainz"]),
    ];
    let had = with_had(shown, |_| None, |n| n == 12);
    assert_eq!(had.iter().map(|v| (v.value.name.as_str(), v.value.had)).collect::<Vec<_>>(), [("Susumu Yokota", true), ("Here Without Records", false), ("Not Here", false)]);
}

/// One resolver for a chip's brightness and its open (0.19.1, seen 2026-12-08 on 0.19.0's staging, also in 0.18.12: Susumu Yokota's
/// "Also as · Ringo" dim, yet its open found Ringo here with *Plantation*). A relation not yet tied to an artist here by id is
/// resolved as its open resolves it (its MusicBrainz id, else its name, `here`): bright where that artist has records, and given
/// that artist's id so the chip opens it by id; one nothing resolves stays not here.
#[test]
fn a_relation_not_yet_tied_is_had_when_its_open_would_find_the_artist() {
    let shown = vec![
        view("performance_name", None, Some(("discogs", "5")), "Ringo", false, &["discogs"]),
        view("member", None, Some(("musicbrainz", "0f2c")), "Found By Its Id", false, &["musicbrainz"]),
        view("member", None, Some(("musicbrainz", "9a9a")), "Here Without Records", false, &["musicbrainz"]),
        view("member", None, Some(("discogs", "8")), "Not Here", false, &["discogs"]),
        view("member", Some("ar-12"), None, "Tied Already", false, &["musicbrainz"]),
    ];
    let here = |r: &RelatedArtist| match (r.source.as_deref(), r.id.as_deref(), r.name.as_str()) {
        (Some("musicbrainz"), Some("0f2c"), _) => Some(30),
        (Some("musicbrainz"), Some("9a9a"), _) => Some(40),
        (_, _, "Ringo") => Some(20),
        _ => None,
    };
    let had = with_had(shown, here, |n| n == 12 || n == 20 || n == 30);
    assert_eq!(
        had.iter().map(|v| (v.value.name.as_str(), v.value.artist.as_deref(), v.value.had)).collect::<Vec<_>>(),
        [
            ("Ringo", Some("ar-20"), true),
            ("Found By Its Id", Some("ar-30"), true),
            ("Here Without Records", Some("ar-40"), false),
            ("Not Here", None, false),
            ("Tied Already", Some("ar-12"), true),
        ]
    );
}
