//! Discogs side letters as sides, and a side's disc (SCENARIOS-SD, 0.19.x): a vinyl record's positions A1, B2 are sides numbered
//! from 1, its sides paired into discs by the format's quantity. Pure: the record's read hands its tracklist rows and the format's
//! quantity; a list place's disc is its side's disc (SD.3). How files are matched to the list is not this rule's.

/// One row of a Discogs tracklist: its position as Discogs writes it, and whether it is a heading or an index row (no track).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row<'a> {
    pub position: &'a str,
    pub heading: bool,
}

/// A track's place on its record as its list gives it; any part may be unknown (an unknown form keeps only the record's order).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListPlace {
    pub side: Option<String>,
    pub disc: Option<u32>,
    pub number: Option<u32>,
    /// A sub-track's letter ("A1a": side A, 1, "a").
    pub sub: Option<String>,
}

/// The disc of a record's `index`-th side (from 0, in the list's order), its format's quantity `quantity` (SD.2): two sides a disc,
/// the last disc taking what is left; no quantity, pairs.
pub fn side_disc(index: usize, quantity: Option<u32>) -> u32 {
    let paired = u32::try_from(index / 2 + 1).unwrap_or(u32::MAX);
    match quantity {
        Some(q) if q > 0 => paired.min(q),
        _ => paired,
    }
}

/// Each row's place, in the list's order; none for a heading or index row (SD.1–SD.5). A side's disc by the order its letters first
/// come in the list.
pub fn places(rows: &[Row], quantity: Option<u32>) -> Vec<Option<ListPlace>> {
    let read: Vec<Option<Position>> = rows.iter().map(|r| (!r.heading).then(|| position(r.position))).collect();
    let mut sides: Vec<&str> = Vec::new();
    for p in read.iter().flatten() {
        if let Position::Side { side, .. } = p {
            if !sides.contains(side) {
                sides.push(*side);
            }
        }
    }
    read.iter()
        .map(|p| {
            p.as_ref().map(|p| match p {
                Position::Side { side, number, sub } => ListPlace {
                    side: Some((*side).to_string()),
                    disc: sides.iter().position(|s| s == side).map(|i| side_disc(i, quantity)),
                    number: Some(*number),
                    sub: sub.map(|c| c.to_string()),
                },
                Position::Disc { disc, number } => ListPlace { side: None, disc: Some(*disc), number: Some(*number), sub: None },
                Position::Number(n) => ListPlace { side: None, disc: None, number: Some(*n), sub: None },
                Position::Unknown => ListPlace::default(),
            })
        })
        .collect()
}

/// Each row's place on its disc as a record's list keeps it (`RefTrack`'s disc and position; SD.2, SD.3): its disc (its side's,
/// else the disc its position says, else the disc before it, else 1) and its place counted along that disc in the list's order
/// (A1, A2, B1 on one disc: 1, 2, 3); none for a heading or index row.
pub fn disc_places(rows: &[Row], quantity: Option<u32>) -> Vec<Option<(u32, u32)>> {
    let mut counts: std::collections::BTreeMap<u32, u32> = std::collections::BTreeMap::new();
    let mut last = 1u32;
    places(rows, quantity)
        .into_iter()
        .map(|p| {
            let disc = p?.disc.unwrap_or(last);
            last = disc;
            let n = counts.entry(disc).or_insert(0);
            *n += 1;
            Some((disc, *n))
        })
        .collect()
}

/// A position as Discogs writes it, read.
enum Position<'a> {
    /// "A1", "A", "AA", "A1a": its side's letters, its number on the side (1 where none is written), a sub-track's letter.
    Side { side: &'a str, number: u32, sub: Option<char> },
    /// "CD1-3", "1-3", "1.3": disc 1, track 3.
    Disc { disc: u32, number: u32 },
    /// "7": a number, no side.
    Number(u32),
    /// Any other form: only the record's order.
    Unknown,
}

fn position(p: &str) -> Position<'_> {
    let p = p.trim();
    if let Ok(n) = p.parse::<u32>() {
        return Position::Number(n);
    }
    let letters = p.len() - p.trim_start_matches(|c: char| c.is_ascii_alphabetic()).len();
    let (head, rest) = p.split_at(letters);
    if let Some((disc, number)) = rest.split_once(['-', '.']) {
        if let (Ok(disc), Ok(number)) = (disc.parse::<u32>(), number.parse::<u32>()) {
            return Position::Disc { disc, number };
        }
        return Position::Unknown;
    }
    if head.is_empty() || !head.chars().all(|c| c.is_ascii_uppercase()) {
        return Position::Unknown;
    }
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (number, tail) = rest.split_at(digits);
    let number = if number.is_empty() { Some(1) } else { number.parse::<u32>().ok() };
    let mut tail = tail.chars();
    let sub = match (tail.next(), tail.next()) {
        (None, _) => None,
        (Some(c), None) if c.is_ascii_lowercase() && digits > 0 => Some(c),
        _ => return Position::Unknown,
    };
    match number {
        Some(number) => Position::Side { side: head, number, sub },
        None => Position::Unknown,
    }
}

#[cfg(test)]
mod tests;
