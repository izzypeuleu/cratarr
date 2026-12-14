//! SCENARIOS-DC1b step 6's pure halves, by hand (`cratarr_domain::live`): the crates a write tells the change log (CT6), a stale edit
//! (T-DC1b-19), and where a kept track's sheet opens from (TK12).

use std::collections::BTreeMap;

use cratarr_domain::live::{Kept, Told, kept_opened, stale, told};
use cratarr_domain::sheet::Opened;

/// One account's crates as kept: (id, there as one's own, what is kept of it).
fn kept(rows: &[(&str, bool, &str)]) -> BTreeMap<String, (bool, String)> {
    rows.iter().map(|(id, there, v)| (id.to_string(), (*there, v.to_string()))).collect()
}

/// CT6: the crates a write tells. alice's Dub (`c1`) and Night (`c2`), her own; Unlisted, a fixed crate, kept only as what she added
/// to it.
#[test]
fn a_write_tells_each_crate_it_changed() {
    let at_first = kept(&[("c1", true, "Dub: style is Dub"), ("c2", true, "Night: Glass Harbour"), ("unlisted", false, "added: artist is not Beckon")]);
    let table: [(&str, BTreeMap<String, (bool, String)>, Vec<(&str, Told)>); 7] = [
        ("nothing changed", at_first.clone(), vec![]),
        (
            "Dub renamed, its conditions changed",
            kept(&[("c1", true, "Dub Nights: Kite Theory"), ("c2", true, "Night: Glass Harbour"), ("unlisted", false, "added: artist is not Beckon")]),
            vec![("c1", Told::Changed)],
        ),
        ("Night deleted", kept(&[("c1", true, "Dub: style is Dub"), ("unlisted", false, "added: artist is not Beckon")]), vec![("c2", Told::Gone)]),
        (
            "Night deleted, what it left out kept beside it",
            kept(&[("c1", true, "Dub: style is Dub"), ("c2", false, "left out: tr-423"), ("unlisted", false, "added: artist is not Beckon")]),
            vec![("c2", Told::Gone)],
        ),
        (
            "a new crate",
            kept(&[("c1", true, "Dub: style is Dub"), ("c2", true, "Night: Glass Harbour"), ("c3", true, "Late"), ("unlisted", false, "added: artist is not Beckon")]),
            vec![("c3", Told::Changed)],
        ),
        (
            "a fixed crate's own addition taken back: still there, changed",
            kept(&[("c1", true, "Dub: style is Dub"), ("c2", true, "Night: Glass Harbour")]),
            vec![("unlisted", Told::Changed)],
        ),
        (
            "two at once, each told once, by id",
            kept(&[("c1", true, "Dub: left out tr-425"), ("c2", true, "Night: Glass Harbour"), ("unlisted", false, "added: artist is not Kite Theory")]),
            vec![("c1", Told::Changed), ("unlisted", Told::Changed)],
        ),
    ];
    for (what, after, want) in table {
        let want: Vec<(String, Told)> = want.into_iter().map(|(id, t)| (id.to_string(), t)).collect();
        assert_eq!(told(&at_first, &after), want, "{what}");
    }
    // Undone: a deleted crate put back is told as changed (there again).
    let gone = kept(&[("c1", true, "Dub: style is Dub")]);
    assert_eq!(told(&gone, &kept(&[("c1", true, "Dub: style is Dub"), ("c2", true, "Night: Glass Harbour")])), vec![("c2".to_string(), Told::Changed)], "Night's delete undone");
}

/// T-DC1b-19: an edit read at a rev is stale once the item's last change was logged after it.
#[test]
fn a_stale_edit_is_one_read_before_the_items_last_change() {
    let table = [
        ("no change logged", 10, None, 0, false),
        ("its last change before the read", 10, Some(7), 0, false),
        ("its last change the read's own", 10, Some(10), 0, false),
        ("changed after the read (the phone's rename)", 10, Some(11), 0, true),
        ("read at 0 (never read), changed since", 0, Some(1), 0, true),
        // DC1b.4's leftover: a pruned row never reads as "never changed".
        ("no row, read below the floor: the log can't tell", 10, None, 12, true),
        ("no row, read at the floor: nothing since", 12, None, 12, false),
        ("no row, read above the floor", 20, None, 12, false),
        ("its row above the floor, before the read", 20, Some(15), 12, false),
        ("its row after a read below the floor", 10, Some(15), 12, true),
    ];
    for (what, read, logged, floor, want) in table {
        assert_eq!(stale(read, logged, floor), want, "{what}");
    }
}

/// TK12: a kept track's entity is cached as its sheet opens on the device: in its playlist's or crate's list, else from Downloads.
#[test]
fn a_kept_tracks_sheet_opens_where_the_device_shows_it() {
    for (kind, want) in [(Kept::Playlist, Opened::List), (Kept::Crate, Opened::List), (Kept::Album, Opened::Downloads), (Kept::Artist, Opened::Downloads)] {
        assert_eq!(kept_opened(kind), want, "{kind:?}");
    }
}
