//! SCENARIOS-AN2 AN2.1, by hand: what 0.18's step does with each `analysis_shape` row's signals (rows C1-C8).

use cratarr_domain::upgrade_signals::{Analysed, Carry, DropWhy, FileNow, carry};

const FORMAT: u8 = 3;

#[test]
fn the_step_carries_what_is_served_and_drops_what_has_no_file() {
    let file = |size, mtime, gone| Some(FileNow { size, mtime, gone });
    let analysed = |size, mtime| Some(Analysed { size, mtime });
    let current = [FORMAT, 1, 2, 3];
    let older = [2u8, 1, 2, 3];
    let rows: [(&str, Option<&[u8]>, Option<FileNow>, Option<Analysed>, Carry); 9] = [
        ("C1", Some(&current), file(10, 5, false), analysed(10, 5), Carry::Carry),
        ("C2", None, file(10, 5, false), analysed(10, 5), Carry::Leave),
        ("C3", Some(&current), None, None, Carry::Drop(DropWhy::NoFile)),
        ("C4", None, None, None, Carry::Drop(DropWhy::NoFile)),
        ("C5", Some(&current), file(12, 5, false), analysed(10, 5), Carry::Leave),
        ("C6", Some(&older), file(10, 5, false), analysed(10, 5), Carry::Leave),
        ("C7", Some(&current), file(10, 5, true), analysed(10, 5), Carry::Carry),
        // C8: a file in a library switched off is a present file here: switches are no part of the catalogue's rows.
        ("C8", Some(&current), file(10, 5, false), analysed(10, 5), Carry::Carry),
        // An empty blob counts as current (as the visuals read it); with no analysis of the file now, nothing is served.
        ("C1b", Some(&[]), file(10, 5, false), None, Carry::Leave),
    ];
    for (row, signals, f, a, want) in rows {
        assert_eq!(carry(signals, f, a, FORMAT), want, "{row}");
    }
}
