//! Excluding an artist everywhere (decision 0083; the owner, 2026-10-30): one list per account, read by every automatic pick:
//! every crate (the fixed ones too), Radio and Autoplay, the shuffles, Discover and Home's shelves. Any credit counts: a track
//! crediting the artist (main or featured, by the catalogue's credit) is left out, and so is an album whose album artist is them.
//! Played by hand, they play, as an excluded track does.
//!
//! **Kept by artist, shown by name** (SCENARIOS-NAMES NAMES.17, OQ-NAMES-5 (a); DC3a 3a-3): an entry is an artist's id (`ar-<n>`),
//! matched against a file's credited artists by id (`Facts::credits`, the catalogue's), so a rename or a join keeps it hiding and a
//! namesake is never hidden with it. An entry naming no artist here is kept by its name's key (`key`) and matched by the one name of
//! a credited artist until an artist of the name exists, then resolved to it (T-NAMES-8, `resolved`). An entry the upgrade kept as
//! its own list (OQ-DC3-6 (b)) is its records' ids (`al-<n>`). Never a credit's text cut into names.

use std::collections::{HashMap, HashSet};

/// An artist's key: their name as the list keeps it, and as the Artist filter matches it. A name of no letters or
/// digits ("!!!") is its own key, lowercased, so it is still an artist.
pub fn key(name: &str) -> String {
    let name = name.trim();
    match crate::names::loose(name) {
        k if k.is_empty() => name.to_lowercase(),
        k => k,
    }
}

/// Whether a file, a song or a record credits what an account left out everywhere (`out`: artists by id, `ar-<n>`; the keys of the
/// entries naming no artist here; the records of an entry kept as its own list, `al-<n>`): one of its credited artists by id
/// (`credits`), its record, or a credited artist whose one name (`names`) an entry by name names (T-NAMES-8). Never a part of a
/// credit's text (F54.4 (3)).
pub fn out_of<S: AsRef<str>>(credits: &[S], names: &[S], record: Option<&str>, out: &HashSet<String>) -> bool {
    !out.is_empty() && out_by(credits, names, record, |e| out.contains(e))
}

/// `out_of` over any list of entries (`holds` one of them): a crate's stored condition holds them as a list.
pub fn out_by<S: AsRef<str>>(credits: &[S], names: &[S], record: Option<&str>, holds: impl Fn(&str) -> bool) -> bool {
    credits.iter().any(|c| holds(c.as_ref())) || record.is_some_and(&holds) || names.iter().any(|n| holds(&key(n.as_ref())))
}

/// Whether a name from outside the catalogue (a Listed artist identity could not judge to an artist here) is one an entry by name
/// names (T-NAMES-8).
pub fn named_out(name: &str, out: &HashSet<String>) -> bool {
    !out.is_empty() && out.contains(&key(name))
}

/// Whether an entry (an Out entry's, a crate condition's value) is kept by an id: an artist's (`ar-<n>`), or an own list's record
/// (`al-<n>`) or track (`tr-<n>`); else it is a name (T-NAMES-8).
pub fn by_id(entry: &str) -> bool {
    [crate::ids::ARTIST, crate::ids::ALBUM, crate::ids::SONG].iter().any(|p| entry.strip_prefix(p).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())))
}

/// What an entry is known by: its id as it is, a name by its key.
pub fn entry_key(entry: &str) -> String {
    if by_id(entry) { entry.to_string() } else { key(entry) }
}

/// Whether a file credits what an "Artist is" value names (UPG.4, T-DC3-36): an artist by id among its credited artists (main or
/// featured, `credits`), an own list's record (`record`) or track (`song`) by its id, else a credited artist's one name (`names`) by
/// the name's key (T-NAMES-8's way). Never a part of a credit's text.
pub fn credits_entry<S: AsRef<str>>(credits: &[S], names: &[S], record: Option<&str>, song: Option<&str>, entry: &str) -> bool {
    if by_id(entry) {
        credits.iter().any(|c| c.as_ref() == entry) || record == Some(entry) || song == Some(entry)
    } else {
        names_artist(names, entry)
    }
}

/// Whether one of these credited artists' one names is `name`, by its key: an "Artist is" value naming no artist here.
pub fn names_artist<S: AsRef<str>>(names: &[S], name: &str) -> bool {
    let k = key(name);
    !k.is_empty() && names.iter().any(|n| key(n.as_ref()) == k)
}

/// Each name with its key: the Artist filter's values, one a name.
pub fn keyed<S: AsRef<str>>(names: &[S]) -> impl Iterator<Item = (String, &str)> {
    names.iter().map(|n| (key(n.as_ref()), n.as_ref()))
}

/// What the entries by name (`keys`) resolve to now (T-NAMES-8): for each key, every artist here (`artists`: id and one name, in
/// their order) whose one name has it. A key none has is left out: it stays by name.
pub fn resolved<'a>(keys: &[String], artists: &'a [(String, String)]) -> HashMap<String, Vec<&'a (String, String)>> {
    let wanted: HashSet<&str> = keys.iter().map(String::as_str).collect();
    let mut out: HashMap<String, Vec<&'a (String, String)>> = HashMap::new();
    for a in artists {
        let k = key(&a.1);
        if wanted.contains(k.as_str()) {
            out.entry(k).or_default().push(a);
        }
    }
    out
}

/// Words that join two artists in one credit ("A feat. B", "A x B", "A vs. B", "A with B"), in 0.17's rule.
const JOINING: [&str; 6] = ["feat", "ft", "featuring", "x", "vs", "with"];

/// **0.17's rule, read once by 0.18's step** (NAMES.13, UPG.2: what an entry hid by the files' credit text, kept as it ran): the
/// artists one credit names, each by their key and as written, the whole credit and each artist in it, split where a credit list
/// joins them (at "&", ",", ";", " / ", brackets and the joining words). The whole credit is named as its first artist where they
/// are one ("Air feat. Beck" is Air's). No pick, filter or Out reads it since 0.18 (F54.4 (3)).
pub fn credit_names(credit: &str) -> Vec<(String, String)> {
    let credit = credit.trim();
    let mut parts: Vec<(String, String)> = Vec::new();
    let marked: String = credit
        .replace(" / ", "\u{1}")
        .chars()
        .map(|c| if matches!(c, '&' | ',' | ';' | '(' | ')' | '[' | ']') { '\u{1}' } else { c })
        .collect();
    for chunk in marked.split('\u{1}') {
        let mut part: Vec<&str> = Vec::new();
        for w in chunk.split_whitespace().chain(std::iter::once("ft")) {
            let joining = JOINING.contains(&w.to_lowercase().trim_end_matches('.'));
            if !joining {
                part.push(w);
            } else if !part.is_empty() {
                let name = part.join(" ");
                parts.push((key(&name), name));
                part.clear();
            }
        }
    }
    let whole = key(credit);
    let named = parts.iter().find(|(k, _)| *k == whole).map_or_else(|| credit.to_string(), |(_, n)| n.clone());
    let mut out: Vec<(String, String)> = Vec::new();
    for (k, n) in std::iter::once((whole, named)).chain(parts) {
        if !k.is_empty() && !out.iter().any(|(x, _)| *x == k) {
            out.push((k, n));
        }
    }
    out
}

/// The keys one credit names in 0.17's rule (`credit_names`): what 0.18's step reads an entry's 0.17 hiding by.
pub fn credit_keys(credit: &str) -> Vec<String> {
    credit_names(credit).into_iter().map(|(k, _)| k).collect()
}

/// Whether a file of these credits (its artist, album artist and artists list as its tags write them) was hidden by an entry of
/// `key` in 0.17 (0.17's rule, `credit_keys`): what 0.18's step reads (NAMES.13, UPG.2, F54.7).
pub fn hid_in_017<S: AsRef<str>>(credits: &[S], key: &str) -> bool {
    credits.iter().any(|c| credit_keys(c.as_ref()).iter().any(|k| k == key))
}

/// Whether one of an artist's names (its shown name, the files' spellings beside its id) is the name an entry of `key` names: whom
/// 0.18's step resolves an entry to (T-NAMES-7).
pub fn named_by<S: AsRef<str>>(names: &[S], key: &str) -> bool {
    !key.is_empty() && names.iter().any(|n| self::key(n.as_ref()) == key)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0.17's rule, as 0.18's step reads it (the pins of 0.10, kept as it ran).
    #[test]
    fn a_featured_artist_and_a_collaborator_were_credited_in_0_17() {
        assert_eq!(credit_keys("Beyoncé feat. Jay-Z"), ["beyonce", "jayz"]);
        assert_eq!(credit_keys("Daft Punk (ft. Pharrell Williams)"), ["daftpunk", "pharrellwilliams"]);
        assert_eq!(credit_keys("Bonobo & Totally Enormous Extinct Dinosaurs"), ["bonoboandtotallyenormousextinctdinosaurs", "bonobo", "totallyenormousextinctdinosaurs"]);
        assert_eq!(credit_keys("Skrillex x Four Tet, Flowdan"), ["skrillexxfourtetflowdan", "skrillex", "fourtet", "flowdan"]);
        assert!(credit_keys("The Avalanches").contains(&key("avalanches")), "loosely: a leading the counts for nothing");
        assert!(!credit_keys("Becky Hill").contains(&key("Beck")), "a whole name, not a part of one");
        assert!(!credit_keys("AC/DC").contains(&key("DC")), "a slash inside a name is the name");
        let names = |c: &str| credit_names(c).into_iter().map(|(_, n)| n).collect::<Vec<_>>();
        assert_eq!(names("Air feat. Beck"), ["Air", "Beck"], "the whole credit is its first artist's");
        assert_eq!(names("Beck & Air"), ["Beck & Air", "Beck", "Air"]);
        assert_eq!(names("Daft Punk (FT. Pharrell Williams)"), ["Daft Punk", "Pharrell Williams"], "a joining word in any case");
        assert_eq!(names("AC/DC"), ["AC/DC"]);
        assert_eq!((key("!!!"), key("  ")), ("!!!".to_string(), String::new()), "a name of no letters is its own");
    }

    /// An entry by name resolves to every artist whose one name has its key (T-NAMES-8); a key none has stays by name; Out matches
    /// ids, records and those names, never a part of a credit.
    #[test]
    fn an_entry_by_name_resolves_to_each_artist_of_its_name() {
        let artists = [("ar-1".to_string(), "Night Harbour".to_string()), ("ar-2".to_string(), "Night Harbour".to_string()), ("ar-3".to_string(), "Kelpe".to_string())];
        let found = resolved(&[key("NIGHT HARBOUR"), key("Low Tide Choir")], &artists);
        assert_eq!(found.get(&key("night harbour")).map(|a| a.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>()), Some(vec!["ar-1", "ar-2"]));
        assert!(!found.contains_key(&key("Low Tide Choir")), "none of the name: it stays by name");
        let out: HashSet<String> = [key("Low Tide Choir"), "ar-3".to_string(), "al-9".to_string()].into();
        assert!(out_of(&["ar-7"], &["Low Tide Choir"], None, &out) && out_of(&["ar-3"], &["Kelpe"], None, &out) && out_of(&["ar-8"], &["X"], Some("al-9"), &out));
        assert!(!out_of(&["ar-4"], &["Kelpe & Choir"], Some("al-1"), &out), "never a part of a credit");
        assert!(named_out("low tide choir", &out) && !named_out("Kelpe", &out), "a Listed name by an entry by name only");
        assert!(names_artist(&["The Avalanches"], "avalanches") && !names_artist(&["Becky Hill"], "Beck"));
    }
}
