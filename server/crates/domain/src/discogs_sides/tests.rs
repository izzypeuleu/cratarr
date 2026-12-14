use super::*;

fn row(position: &str) -> Row<'_> {
    Row { position, heading: false }
}

fn at(side: Option<&str>, disc: Option<u32>, number: Option<u32>, sub: Option<&str>) -> Option<ListPlace> {
    Some(ListPlace { side: side.map(str::to_string), disc, number, sub: sub.map(str::to_string) })
}

/// SD.1, SD.3: A1, A2, B1, B2 are sides A and B, each from 1; one disc.
#[test]
fn side_letters_are_sides_numbered_from_one() {
    assert_eq!(
        places(&[row("A1"), row("A2"), row("B1"), row("B2")], Some(1)),
        [at(Some("A"), Some(1), Some(1), None), at(Some("A"), Some(1), Some(2), None), at(Some("B"), Some(1), Some(1), None), at(Some("B"), Some(1), Some(2), None)]
    );
}

/// SD.2: the sides' discs: (what, sides, quantity) → each side's disc.
#[test]
fn a_sides_disc_is_its_pair() {
    let cases: [(&str, usize, Option<u32>, &[u32]); 6] = [
        ("2× Vinyl, A–D: pairs", 4, Some(2), &[1, 1, 2, 2]),
        ("3× Vinyl, A–F: pairs", 6, Some(3), &[1, 1, 2, 2, 3, 3]),
        ("a 3-sided 2LP, A–C", 3, Some(2), &[1, 1, 2]),
        ("a 3LP of five sides, the last one-sided", 5, Some(3), &[1, 1, 2, 2, 3]),
        ("one disc, three letters: the last disc takes what is left", 3, Some(1), &[1, 1, 1]),
        ("no quantity: pairs", 4, None, &[1, 1, 2, 2]),
    ];
    for (what, sides, quantity, want) in cases {
        assert_eq!((0..sides).map(|i| side_disc(i, quantity)).collect::<Vec<_>>(), want, "{what}");
    }
}

/// SD.2, SD.3: a double LP's list places take their side's disc.
#[test]
fn a_list_places_disc_is_its_sides() {
    let got = places(&[row("A1"), row("B1"), row("C1"), row("C2"), row("D1")], Some(2));
    assert_eq!(got.iter().map(|p| p.as_ref().and_then(|p| p.disc)).collect::<Vec<_>>(), [Some(1), Some(1), Some(2), Some(2), Some(2)]);
    assert_eq!(got.iter().map(|p| p.as_ref().and_then(|p| p.number)).collect::<Vec<_>>(), [Some(1), Some(1), Some(1), Some(2), Some(1)]);
}

/// SD.4: odd positions; a heading row is no track; an unknown form keeps only the record's order.
#[test]
fn odd_positions() {
    let rows = [
        Row { position: "", heading: true },
        row("A"),
        row("AA"),
        row("A1a"),
        row("A1b"),
        row("CD1-3"),
        row("1-3"),
        row("Bonus?"),
    ];
    assert_eq!(
        places(&rows, None),
        [
            None,
            at(Some("A"), Some(1), Some(1), None),
            at(Some("AA"), Some(1), Some(1), None),
            at(Some("A"), Some(1), Some(1), Some("a")),
            at(Some("A"), Some(1), Some(1), Some("b")),
            at(None, Some(1), Some(3), None),
            at(None, Some(1), Some(3), None),
            Some(ListPlace::default()),
        ]
    );
}

/// SD.5: a CD's positions 1…12 are numbers, no sides, no disc said.
#[test]
fn numbers_are_no_sides() {
    let positions: Vec<String> = (1..=12).map(|n| n.to_string()).collect();
    let rows: Vec<Row> = positions.iter().map(|p| row(p)).collect();
    let got = places(&rows, Some(1));
    assert!(got.iter().all(|p| p.as_ref().is_some_and(|p| p.side.is_none())), "no sides");
    assert_eq!(got.iter().map(|p| p.as_ref().and_then(|p| p.number)).collect::<Vec<_>>(), (1..=12).map(Some).collect::<Vec<_>>());
}

/// SD.2, SD.3: a list's places by disc, as a record's list keeps them: (what, positions ("" a heading), quantity) → each place.
#[test]
fn a_lists_places_are_counted_along_each_disc() {
    type Case<'a> = (&'a str, &'a [&'a str], Option<u32>, &'a [Option<(u32, u32)>]);
    let cases: [Case; 6] = [
        ("2× Vinyl: two sides a disc, counted along it", &["A1", "A2", "B1", "C1", "D1", "D2"], Some(2), &[Some((1, 1)), Some((1, 2)), Some((1, 3)), Some((2, 1)), Some((2, 2)), Some((2, 3))]),
        ("a heading row: no place, not counted", &["A1", "", "A2"], Some(1), &[Some((1, 1)), None, Some((1, 2))]),
        ("a CD's numbers: one disc", &["1", "2", "3"], Some(1), &[Some((1, 1)), Some((1, 2)), Some((1, 3))]),
        ("disc and track as written", &["1-1", "1-2", "2-1"], Some(2), &[Some((1, 1)), Some((1, 2)), Some((2, 1))]),
        ("sub-tracks counted as tracks", &["A1a", "A1b", "B1"], Some(1), &[Some((1, 1)), Some((1, 2)), Some((1, 3))]),
        ("an unknown form: the disc before it, else 1", &["Bonus?", "A1", "B1", "C1", "Bonus?"], Some(2), &[Some((1, 1)), Some((1, 2)), Some((1, 3)), Some((2, 1)), Some((2, 2))]),
    ];
    for (what, positions, quantity, want) in cases {
        let rows: Vec<Row> = positions.iter().map(|p| Row { position: p, heading: p.is_empty() }).collect();
        assert_eq!(disc_places(&rows, quantity), want, "{what}");
    }
}
