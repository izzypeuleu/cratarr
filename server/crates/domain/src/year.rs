//! A record's year, one rule per shown fact (FINDINGS-SF, the owner 2026-12-03 ~12:00, Q-SF-b: "Original year, edition as
//! detail"): the year every surface shows is the original one, the edition's own year beside it as detail. Pure: the reader hands
//! what it read (the files' original date, the release group's first release as MusicBrainz says it, the files' own date), the
//! answer goes out. A had record's year is read through it at read time and never stored (2026-12-04: one home).

/// A record's years: the one shown, and the edition's own (its files' date) as detail.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Years {
    pub shown: Option<u32>,
    pub edition: Option<u32>,
}

/// The year shown: the hand's; else the earliest of the files' original date (`files_original`), the linked release group's
/// first release (`group_first`, MusicBrainz's original) and the edition's own date (`edition`). An edition dated before both
/// originals is still the earliest known, so shown (2026-12-04: the originals are wrong then). The edition's year
/// is kept as detail whatever is shown. A year 0 is none.
pub fn original_year(hand: Option<u32>, files_original: Option<u32>, group_first: Option<u32>, edition: Option<u32>) -> Years {
    let edition = edition.filter(|y| *y > 0);
    let earliest = [files_original, group_first, edition].into_iter().flatten().filter(|y| *y > 0).min();
    Years { shown: hand.filter(|y| *y > 0).or(earliest), edition }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rule's vectors: (what, hand, files' original, group's first, edition) → (shown, edition). FINDINGS-SF's four records
    /// among them, as production read them.
    #[test]
    fn a_records_year_is_its_original_the_edition_as_detail() {
        let cases: [(&str, Option<u32>, Option<u32>, Option<u32>, Option<u32>, Option<u32>, Option<u32>); 11] = [
            ("a reissue: the files' original before their date", None, Some(1998), None, Some(2013), Some(1998), Some(2013)),
            ("Beautronics al-1754: MusicBrainz's original before the files' date", None, None, Some(1998), Some(2013), Some(1998), Some(2013)),
            ("Skylon al-15", None, None, Some(2008), Some(2012), Some(2008), Some(2012)),
            ("Stillness in Wonderland al-2288", None, None, Some(2016), Some(2017), Some(2016), Some(2017)),
            ("Foreign Affairs al-13230: no date in the files, MusicBrainz's alone", None, None, Some(2025), None, Some(2025), None),
            ("the files' original and MusicBrainz's differ: the earlier", None, Some(2000), Some(1998), Some(2013), Some(1998), Some(2013)),
            ("an edition before both originals: the earliest known still", None, Some(2001), Some(2002), Some(1999), Some(1999), Some(1999)),
            ("the hand's wins, earlier or later", Some(2020), Some(1998), Some(1997), Some(2013), Some(2020), Some(2013)),
            ("only the edition's", None, None, None, Some(2015), Some(2015), Some(2015)),
            ("a year 0 is none", None, Some(0), None, Some(0), None, None),
            ("nothing known", None, None, None, None, None, None),
        ];
        for (what, hand, files, group, edition, shown, detail) in cases {
            assert_eq!(original_year(hand, files, group, edition), Years { shown, edition: detail }, "{what}");
        }
    }
}
