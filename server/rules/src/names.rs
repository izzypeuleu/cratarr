//! Names to match by: how two spellings of one name are told to be one. Pure text work, for the server's imports and
//! for the artists a crate leaves out alike (`excluded_artists`).

/// A name in lower case, the common accents taken off: what `natural_keys` compares.
pub fn name_key(s: &str) -> Vec<char> {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à'..='å' => 'a',
            'ç' => 'c',
            'è'..='ë' => 'e',
            'ì'..='ï' => 'i',
            'ñ' => 'n',
            'ò'..='ö' | 'ø' => 'o',
            'ù'..='ü' => 'u',
            'ý' | 'ÿ' => 'y',
            c => c,
        })
        .collect()
}

/// Two names as `name_key` keys them, in their natural order: numbers by what they count.
pub fn natural_keys(x: &[char], y: &[char]) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (mut i, mut j) = (0, 0);
    while i < x.len() && j < y.len() {
        if x[i].is_ascii_digit() && y[j].is_ascii_digit() {
            let (si, sj) = (i, j);
            while i < x.len() && x[i].is_ascii_digit() {
                i += 1;
            }
            while j < y.len() && y[j].is_ascii_digit() {
                j += 1;
            }
            let digits = |d: &[char]| -> String { d.iter().skip_while(|c| **c == '0').collect() };
            let (n, m) = (digits(&x[si..i]), digits(&y[sj..j]));
            match n.len().cmp(&m.len()).then_with(|| n.cmp(&m)) {
                Ordering::Equal => continue,
                o => return o,
            }
        }
        match x[i].cmp(&y[j]) {
            Ordering::Equal => {
                i += 1;
                j += 1;
            }
            o => return o,
        }
    }
    (x.len() - i).cmp(&(y.len() - j))
}

/// A name to match by: lower case, letters and digits only.
pub fn key(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// A name to match by when its own key finds nothing: accents folded, "&" as "and", without what is in brackets, a
/// "feat." part or a leading "the" ("Beyoncé feat. Jay-Z" is "beyonce"; "The Wall (Remastered)" is "wall").
pub fn loose(s: &str) -> String {
    let lower: String = s.chars().map(fold).collect::<String>().to_lowercase().replace('&', " and ");
    let mut kept = String::new();
    let mut depth = 0u32;
    for c in lower.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => kept.push(c),
            _ => {}
        }
    }
    let words: Vec<&str> = kept.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let end = words.iter().position(|w| matches!(*w, "feat" | "ft" | "featuring")).unwrap_or(words.len());
    let start = usize::from(words.first() == Some(&"the") && end > 1);
    let out: String = words[start..end].concat();
    if out.is_empty() { key(s) } else { out }
}

/// A letter without its accent (the Latin ones; others as they are): the lists' one collation reads it too (`lists::sort_key`).
pub fn fold(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ă' | 'Ą' => 'A',
        'ç' | 'ć' | 'č' => 'c',
        'Ç' | 'Ć' | 'Č' => 'C',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => 'e',
        'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ė' | 'Ę' | 'Ě' => 'E',
        'ì' | 'í' | 'î' | 'ï' | 'ī' | 'į' => 'i',
        'Ì' | 'Í' | 'Î' | 'Ï' | 'Ī' | 'Į' => 'I',
        'ñ' | 'ń' | 'ň' => 'n',
        'Ñ' | 'Ń' | 'Ň' => 'N',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => 'o',
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'Ō' | 'Ő' => 'O',
        'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' => 'u',
        'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ū' | 'Ů' | 'Ű' => 'U',
        'ý' | 'ÿ' => 'y',
        'Ý' | 'Ÿ' => 'Y',
        'š' | 'ś' => 's',
        'Š' | 'Ś' => 'S',
        'ž' | 'ź' | 'ż' => 'z',
        'Ž' | 'Ź' | 'Ż' => 'Z',
        'ł' => 'l',
        'Ł' => 'L',
        'ř' => 'r',
        'Ř' => 'R',
        'đ' => 'd',
        'Đ' => 'D',
        'ß' => 's',
        '’' | '‘' | '`' => '\'',
        c => c,
    }
}

/// SCENARIOS-DC3 ENT.13 (SB5.2): an artist page's words where nothing of the artist is here, from its state alone, the server's,
/// another server's and the device's artist alike: "Nothing by X here" where it has no record of its own here (`own`) and no list
/// kept of what it made (`listed`); none where either is filled (SB5's pin).
pub fn nothing_by(name: &str, own: usize, listed: usize) -> Option<String> {
    let name = name.trim();
    (own == 0 && listed == 0 && !name.is_empty()).then(|| format!("Nothing by {name} here"))
}

/// A credit as one text, where only text fits (a card's line, a track's line, the player, the notification): the one formatter the
/// server, the page (index.wasm) and the device (rules-ffi) share (NAMES.24; the owner, 2026-11-20 ~18:35, "A & B", "A, B & C";
/// SCENARIOS-CRED CRED.27, the owner's credit model, 2026-11-21 14:24). It takes the credit's ordered list: each entry's name and the
/// phrase printed after it ("Rowan Fell feat. Oda Brenn", "Commodo x Alfa Mist"); an entry with none, its own join, ", " within a
/// run and " & " before the run's last. A phrase has a space on each side, a comma none before it ("Rowan Fell, Oda Brenn",
/// FINDINGS-SF §3.2). A separator ("/", ";") is never printed; the word "and" prints as "&" (0.19.9). An empty name is no artist.
pub fn credit_text(entries: &[(&str, Option<&str>)]) -> String {
    // The word "and" (a comma before it or not) prints as "&" (0.19.9, the owner); every other phrase as given.
    let and = |p: &str| ["and", ", and", ",and"].iter().any(|w| p.eq_ignore_ascii_case(w));
    let entries: Vec<(&str, Option<&str>)> = entries
        .iter()
        .map(|(n, p)| (n.trim(), p.map(str::trim).filter(|p| !is_separator(p)).map(|p| if and(p) { "&" } else { p })))
        .filter(|(n, _)| !n.is_empty())
        .collect();
    let mut out = String::new();
    for (i, (name, phrase)) in entries.iter().enumerate() {
        out.push_str(name);
        if i + 1 == entries.len() {
            break;
        }
        match phrase {
            // A comma joins as a comma does, with no space before it ("Rowan Fell, Oda Brenn"), a phrase that begins with one too
            // (", and"); every other phrase has a space on each side.
            Some(p) if p.starts_with(',') => {
                out.push_str(p);
                out.push(' ');
            }
            Some(p) => {
                out.push(' ');
                out.push_str(p);
                out.push(' ');
            }
            // Its own join: " & " before the last of a run of entries with no phrase, ", " within it.
            None => out.push_str(if i + 2 == entries.len() || entries[i + 1].1.is_some() { " & " } else { ", " }),
        }
    }
    out
}

/// Whether a joining text is a list separator, never a phrase (CRED.24): "/" and ";", and nothing at all.
pub fn is_separator(join: &str) -> bool {
    matches!(join.trim(), "" | "/" | ";")
}

/// The phrase printed after an entry of a worked-out credit (CRED.27, NAMES.24, amended): the hand's (MATCH.11's split keeps its
/// printed phrase); then the files', where they name the same artists as the worked-out credit and it is a real phrase, never a
/// separator; then the first confirming source's (in the order they answered: T-NAMES-13); else none (`credit_text`'s own join).
pub fn phrase_of<'a>(hand: Option<&'a str>, files: Option<&'a str>, files_name_the_same: bool, sources: &[&'a str]) -> Option<&'a str> {
    let real = |p: &&str| !is_separator(p);
    hand.filter(real).or(files.filter(|_| files_name_the_same).filter(real)).or_else(|| sources.iter().copied().find(real))
}

/// One artist of a credit as F54's rule names it (SCENARIOS-DC3 F54.1): its name, the id the files or a source pair it with, and
/// the phrase printed after it.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Part {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phrase: Option<String>,
}

/// A credit's artists as F54 works them out, and the text it prints where that is not its artists' own: the files' whole line, kept
/// whole by the placeholder rule over a part's id (T-DC3-31).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Parts {
    pub parts: Vec<Part>,
    pub text: Option<String>,
}

/// F54: a credit splits only where the files or a source name each artist (SCENARIOS-DC3 F54.1; the one splitter, used everywhere a
/// credit string becomes artists). `parts`: the credit as the files name it apart (a list tag, else its line as the library's
/// separators split it: the library's rule, never F54's own), each with the id the files pair it with and the phrase after it; `whole`:
/// the names the same record's files name whole (T-DC3-9: never a name across records); `source`: a source's credit for the same
/// record, its names with their ids.
/// - **A placeholder part** ("Friends", `crates::placeholder`) makes the credit one, never an artist, id or not (OQ-DC3-5 (a)): the
///   whole line as one artist (F54.1 (n), (n2)); where the one other part has the files' id, that id's holder, the whole line its text
///   (T-DC3-31, (n4)). A whole credit that is a placeholder word is a band's name, its artist (T-DC3-38, (z2)).
/// - **One part** splits where a source names each of it in order, its names joined the part (F54.1 (x), CRED.19 (b)): the source's
///   names with their ids; else where the record's files name each of it whole (F54.1 (m)); each joined by a phrase ("&", "and", ",",
///   "x", "with", "vs."), kept as the line prints it. Else it is one ((o)-(r), (z1), (y)).
/// - **Parts the files name apart** stay as they are ((n3), (t), (u)).
pub fn credit_parts(parts: &[Part], whole: &[&str], source: &[Part]) -> Parts {
    let placeholder = crate::crates::placeholder;
    let print = |parts: &[Part]| credit_text(&parts.iter().map(|p| (p.name.as_str(), p.phrase.as_deref())).collect::<Vec<_>>());
    if parts.len() > 1 {
        if !parts.iter().any(|p| placeholder(&p.name)) {
            return Parts { parts: parts.to_vec(), text: None };
        }
        let text = print(parts);
        let others: Vec<&Part> = parts.iter().filter(|p| !placeholder(&p.name)).collect();
        return match others.as_slice() {
            [one] if one.id.is_some() => Parts { parts: vec![Part { name: one.name.clone(), id: one.id.clone(), phrase: None }], text: Some(text) },
            _ => Parts { parts: vec![Part { name: text, id: None, phrase: None }], text: None },
        };
    }
    let Some(one) = parts.first() else { return Parts::default() };
    let names: Vec<&str> = source.iter().map(|p| p.name.as_str()).collect();
    if names.len() > 1
        && let Some(tiles) = tiled(&one.name, &names, true)
    {
        let parts = tiles.into_iter().map(|(k, _, phrase)| Part { name: source[k].name.clone(), id: source[k].id.clone(), phrase }).collect();
        return Parts { parts, text: None };
    }
    if let Some(tiles) = tiled(&one.name, whole, false).filter(|t| !t.iter().any(|(_, n, _)| placeholder(n))) {
        let parts = tiles.into_iter().map(|(_, name, phrase)| Part { name, id: None, phrase }).collect();
        return Parts { parts, text: None };
    }
    Parts { parts: vec![one.clone()], text: None }
}

/// Whether the text between two names is a phrase joining two artists (F54): a comma, or "&", "and", "x", "with", "vs." (never a
/// separator, never a featuring marker: the list's and the role's own).
fn joins(text: &str) -> bool {
    let t = text.trim();
    let bare = t.trim_start_matches(',').trim();
    !t.is_empty() && (bare.is_empty() || matches!(bare.to_lowercase().as_str(), "&" | "and" | "x" | "×" | "with" | "vs." | "vs" | "+"))
}

/// `line` as `names` joined by phrases: each tile's name (its index in `names`), as the line writes it, and the phrase after it (none
/// after the last), case and accents aside. `all`: every one of `names` once, in any order (a source's credit); else any of them,
/// each a whole name (the record's files').
fn tiled(line: &str, names: &[&str], all: bool) -> Option<Vec<(usize, String, Option<String>)>> {
    let chars: Vec<char> = line.trim().chars().collect();
    let names: Vec<(usize, Vec<char>)> = names.iter().map(|n| (n.trim().chars().count(), name_key(n.trim()))).collect();
    fn walk(chars: &[char], at: usize, names: &[(usize, Vec<char>)], all: bool, out: &mut Vec<(usize, usize, usize)>) -> bool {
        for (k, (n, key)) in names.iter().enumerate() {
            if *n == 0 || (all && out.iter().any(|(used, _, _)| *used == k)) {
                continue;
            }
            if at + n > chars.len() || name_key(&chars[at..at + n].iter().collect::<String>()) != *key {
                continue;
            }
            let end = at + n;
            out.push((k, at, end));
            // Done at the line's end: every name once (a source's), or at least two (the files'), never the line as its own one name.
            if end == chars.len() && if all { out.len() == names.len() } else { out.len() > 1 } {
                return true;
            }
            for next in end + 1..chars.len() {
                let between: String = chars[end..next].iter().collect();
                if joins(&between) && !chars[next].is_whitespace() && walk(chars, next, names, all, out) {
                    return true;
                }
            }
            out.pop();
        }
        false
    }
    let mut spans = Vec::new();
    if !walk(&chars, 0, &names, all, &mut spans) {
        return None;
    }
    Some(
        spans
            .iter()
            .enumerate()
            .map(|(i, (k, from, to))| {
                let name: String = chars[*from..*to].iter().collect();
                let phrase = spans.get(i + 1).map(|(_, next, _)| chars[*to..*next].iter().collect::<String>().trim().to_string());
                (*k, name, phrase)
            })
            .collect(),
    )
}

/// A track's title as a row shows it beside its credit (CRED.28; the owner, ~14:38, "Trim the title on screen"): its "(feat. X)"
/// ("ft.", "featuring", in round or square brackets) taken off where the credit names that guest X (by name, case and accents
/// aside), and that part alone; every other part kept ("[Live]", "(Remix)"); a guest the credit doesn't name, kept. The stored
/// title is never touched: OpenSubsonic, search and the files keep it whole.
pub fn title_shown(title: &str, featured: &[&str]) -> String {
    let lower = title.to_lowercase();
    let mut cut: Vec<(usize, usize)> = Vec::new();
    for (open, close) in [('(', ')'), ('[', ']')] {
        let mut from = 0;
        while let Some(i) = lower[from..].find(open).map(|i| i + from) {
            let Some(j) = lower[i..].find(close).map(|j| j + i) else { break };
            let inner = lower[i + 1..j].trim_start();
            let guest = ["featuring ", "feat. ", "ft. "].iter().find_map(|m| inner.strip_prefix(m)).map(str::trim);
            if guest.is_some_and(|g| featured.iter().any(|f| name_key(f.trim()) == name_key(g))) {
                cut.push((i, j + close.len_utf8()));
            }
            from = j + close.len_utf8();
        }
    }
    cut.sort();
    let mut out = String::new();
    let mut at = 0;
    for (i, j) in cut {
        out.push_str(&title[at..i]);
        at = j;
    }
    out.push_str(&title[at..]);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A track's title as every surface names it (OBJ5, OB2: one name for a track): its name, else its file's name without its
/// extension, never a "…" for an empty one. Each read through the one tag rule (WM.2): a site's stamp is no name, and one beside a
/// name is cut ("T2 www." reads "T2", "02 - www.electronicfresh.com.flac" reads "02").
pub fn track_title(name: Option<&str>, file: &str) -> String {
    use crate::hygiene::{Field, value};
    if let Some(name) = name.and_then(|n| value(Field::Title, n)).map(|n| n.trim().to_string()).filter(|n| !n.is_empty()) {
        return name;
    }
    let base = file.rsplit(['/', '\\']).next().unwrap_or(file);
    let stem = base.rsplit_once('.').map_or(base, |(stem, _)| stem).trim();
    value(Field::Title, stem).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| stem.to_string())
}

/// A track's second line (OBJ5): its credit (by `credit_text`, NAMES.24), then " · " and its record's title line; either alone where
/// the other is none. Rows, cards, the player, the queue, the notification and OpenSubsonic say it by this one rule.
pub fn track_line(credit: &str, record: &str) -> String {
    match (credit.trim(), record.trim()) {
        ("", r) => r.to_string(),
        (c, "") => c.to_string(),
        (c, r) => format!("{c} · {r}"),
    }
}

/// Two spellings of one name, as one credit's names and Health's "maybe one artist" compare them (the owner, 2026-12-08): the text
/// compatibility-decomposed, its marks off, case folded (`matcher::fold`), a name in sort form turned round (`plain_order`, issue
/// #4), a leading "The" off, "&" read as "and", and only letters and digits kept. "YĪN YĪN" and "Yin Yin", "Afu-Ra" and "Afu Ra",
/// "The Federation" and "Federation", "Beatles, The" and "The Beatles" are alike.
pub fn alike_key(s: &str) -> String {
    let folded = plain_order(&crate::matcher::fold(s.trim()));
    let bare = folded.strip_prefix("the ").unwrap_or(&folded);
    bare.replace('&', " and ").chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The articles a name in sort form ends in, alone after its last comma (issue #4, the owner: English, French, Spanish, Dutch,
/// German, Italian and Portuguese), as `matcher::fold` leaves them.
const SORT_ARTICLES: [&str; 21] =
    ["a", "an", "the", "le", "la", "les", "el", "los", "las", "de", "het", "die", "der", "das", "il", "lo", "gli", "i", "o", "os", "as"];

/// A folded name's article and the rest, where it is in sort form (SF1): one of `SORT_ARTICLES` alone after its last comma, a name
/// before it.
fn sort_form_parts(folded: &str) -> Option<(&str, &str)> {
    let (rest, article) = folded.rsplit_once(',')?;
    let (rest, article) = (rest.trim(), article.trim());
    (!rest.is_empty() && SORT_ARTICLES.contains(&article)).then_some((article, rest))
}

/// A folded name in plain order: one in sort form turned round ("beatles, the" → "the beatles"), any other as it is.
fn plain_order(folded: &str) -> String {
    sort_form_parts(folded).map_or_else(|| folded.to_string(), |(article, rest)| format!("{article} {rest}"))
}

/// Whether a name is in sort form (issue #4, SF1): a lone article after its last comma ("Beatles, The"). Where two spellings fold
/// alike, the plain one is shown (SF2).
pub fn in_sort_form(s: &str) -> bool {
    sort_form_parts(&crate::matcher::fold(s.trim())).is_some()
}

/// A name in sort form turned round as the files spell it, its article first ("Beatles, The" → "The Beatles"); none where it is
/// not in sort form (SF1's test, on the text unfolded).
fn turned_round(s: &str) -> Option<String> {
    let (rest, article) = s.trim().rsplit_once(',')?;
    let (rest, article) = (rest.trim(), article.trim());
    (!rest.is_empty() && SORT_ARTICLES.contains(&crate::matcher::fold(article).as_str())).then(|| format!("{article} {rest}"))
}

/// The spelling one artist field shows of its values (issue #4, SF4, the owner: turn it round): where they are all one name's
/// spellings (`alike_key`), the first plain one, else the first turned round; of different artists the first, as it is.
pub fn shown_spelling(values: &[&str]) -> Option<String> {
    let first = values.first()?;
    let key = alike_key(first);
    if key.is_empty() || values.iter().any(|v| alike_key(v) != key) {
        return Some(first.to_string());
    }
    Some(values.iter().find(|v| !in_sort_form(v)).map_or_else(|| turned_round(first).unwrap_or_else(|| first.to_string()), |v| v.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The owner's fold (2026-12-08, from the library's 37 groups): accents, case, punctuation, spacing, a leading "The" and "&"
    /// for "and" make no other name; any other letter does.
    #[test]
    fn names_alike_fold_accents_case_punctuation_the_and_ampersand() {
        for (a, b) in [
            ("YĪN YĪN", "Yin Yin"),
            ("Afu-Ra", "Afu Ra"),
            ("The Federation", "Federation"),
            ("Fat Freddy's Drop", "Fat Freddys Drop"),
            ("Benoît Pioulard", "Benoit Pioulard"),
            ("Howie B.", "Howie B"),
            ("Simon & Garfunkel", "Simon and Garfunkel"),
            ("ILĀ", "ila"),
        ] {
            assert_eq!(alike_key(a), alike_key(b), "{a} / {b}");
        }
        for (a, b) in [("Theo Parrish", "O Parrish"), ("Curren$y", "Currenty"), ("Bonobo", "Bonobos")] {
            assert_ne!(alike_key(a), alike_key(b), "{a} / {b}");
        }
    }

    /// Issue #4 (SF1, the owner: the articles of English, French, Spanish, Dutch, German, Italian and Portuguese): a lone article
    /// after a name's last comma moves to the front, so a name in sort form folds as the plain one. Nothing else turns round: no
    /// names of people, no article that is not alone after the last comma, none with nothing before its comma. "Me, I" folds as
    /// "I Me": accepted, as a fold alike only offers (Health asks a hand; one track's credits name both spellings only of one
    /// artist), and a lone "I" before a comma or inside a name stays where it is. Red first.
    /// Issue #4 (SF4, the owner: turn it round): an artist field shows, of values that are one name's spellings, the first plain one;
    /// one in sort form alone turned round, its article first as the files spell it; of different artists the first, as it is.
    /// Red first: the skeleton shows the first value as it is.
    #[test]
    fn an_artist_field_shows_its_plain_spelling() {
        for (values, shown) in [
            (&["hawk and a hacksaw, a", "A Hawk and a Hacksaw"][..], Some("A Hawk and a Hacksaw")),
            (&["A Hawk and a Hacksaw", "hawk and a hacksaw, a"][..], Some("A Hawk and a Hacksaw")),
            (&["Beatles, The"][..], Some("The Beatles")),
            (&["hawk and a hacksaw, a"][..], Some("a hawk and a hacksaw")),
            (&["Ärzte, Die", "Ärzte, Die"][..], Some("Die Ärzte")),
            (&["Mutantes, Os"][..], Some("Os Mutantes")),
            (&["Yin Yin", "YĪN YĪN"][..], Some("Yin Yin")),
            (&["Earth, Wind & Fire"][..], Some("Earth, Wind & Fire")),
            (&["Crosby, Stills, Nash & Young"][..], Some("Crosby, Stills, Nash & Young")),
            (&["Holden & Zimpel", "James Holden"][..], Some("Holden & Zimpel")),
            (&["Beatles, The", "Wings"][..], Some("Beatles, The")),
            (&[][..], None),
        ] {
            assert_eq!(shown_spelling(values).as_deref(), shown, "{values:?}");
        }
    }

    #[test]
    fn a_name_in_sort_form_folds_as_the_plain_one() {
        for (a, b) in [
            ("A Hawk and a Hacksaw", "hawk and a hacksaw, a"),
            ("The Beatles", "Beatles, The"),
            ("Beatles", "Beatles, The"),
            ("De Dijk", "Dijk, De"),
            ("Los Lobos", "Lobos, Los"),
            ("Die Ärzte", "Ärzte, Die"),
            ("I Pooh", "Pooh, I"),
            ("Os Mutantes", "Mutantes, Os"),
            ("Il Volo", "Volo, Il"),
            ("Earth, Wind & Fire", "Earth Wind & Fire"),
            ("Me, I", "I Me"),
        ] {
            assert_eq!(alike_key(a), alike_key(b), "{a} / {b}");
        }
        for (a, b) in [
            ("Bach, Johann Sebastian", "Johann Sebastian Bach"),
            ("Tyler, The Creator", "The Creator Tyler"),
            ("Love, The Way", "The Way Love"),
            ("I, Ludicrous", "Ludicrous I"),
            ("Crosby, Stills, Nash & Young", "Young Crosby Stills Nash"),
        ] {
            assert_ne!(alike_key(a), alike_key(b), "{a} / {b}");
        }
        for name in ["Beatles, The", "Hawk and a Hacksaw, A", "Mutantes, Os", "Ärzte, DIE"] {
            assert!(in_sort_form(name), "{name}");
        }
        for name in ["The Beatles", "Earth, Wind & Fire", "Bach, Johann Sebastian", ", The", "The"] {
            assert!(!in_sort_form(name), "{name}");
        }
    }

    /// OBJ5 (DC1b's OB2, moved): a track's words are one rule, its title (its name, else its file's) and its second line (its
    /// credit by the one formatter, then its record's title line), written to shared/track-names.json for the page's, the app's and
    /// the device's tests. Red first: no rule (the title built five ways, "…" for an empty name on one surface, the file's name on
    /// another; "artist · album" joined in place; the file's ARTIST sent raw).
    #[test]
    fn a_tracks_words_are_one_rule() {
        #[derive(serde::Serialize)]
        struct Case {
            name: Option<&'static str>,
            file: &'static str,
            artists: Vec<&'static str>,
            record: &'static str,
            title: String,
            line: String,
        }
        let case = |name: Option<&'static str>, file: &'static str, artists: Vec<&'static str>, record: &'static str| {
            let title = track_title(name, file);
            let line = track_line(&credit_text(&artists.iter().map(|a| (*a, None)).collect::<Vec<_>>()), record);
            Case { name, file, artists, record, title, line }
        };
        let cases = vec![
            case(Some("Pier"), "Glass Harbour/Night Ferry/01 Pier.flac", vec!["Glass Harbour"], "Night Ferry"),
            case(Some("Hydra"), "Deep Harbour/01 Hydra.flac", vec!["Commodo", "Alfa Mist"], "Deep Harbour"),
            case(Some("Echo"), "Deep Harbour/03 Echo.flac", vec!["Anz", "Commodo", "Alfa Mist"], "Deep Harbour"),
            case(None, "Kite Theory/Answered/02 Lamplight.mp3", vec!["Kite Theory"], "Answered"),
            case(Some("  "), "Kite Theory/Answered/03 Morning.mp3", vec![], "Answered"),
            case(Some("Interlude"), "loose/Interlude.flac", vec!["Kite Theory"], ""),
        ];
        assert_eq!(cases[1].line, "Commodo & Alfa Mist · Deep Harbour", "never the file's raw \"Commodo / Alfa Mist\"");
        assert_eq!(cases[2].line, "Anz, Commodo & Alfa Mist · Deep Harbour");
        assert_eq!(cases[3].title, "02 Lamplight", "no name: the file's, never \"…\"");
        assert_eq!((cases[4].title.as_str(), cases[4].line.as_str()), ("03 Morning", "Answered"), "an empty name is none; no credit, the record alone");
        assert_eq!(cases[5].line, "Kite Theory", "no record: the credit alone");
        #[derive(serde::Serialize)]
        struct Shown {
            title: &'static str,
            featured: Vec<&'static str>,
            shown: String,
        }
        #[derive(serde::Serialize)]
        struct Table {
            about: &'static str,
            cases: Vec<Case>,
            /// CRED.28's rows: a title as shown beside a credit featuring these names (`title_shown`).
            titles: Vec<Shown>,
        }
        let titles = TITLE_ROWS.iter().map(|(title, featured, _)| Shown { title, featured: featured.to_vec(), shown: title_shown(title, featured) }).collect();
        let table = Table {
            about: "A track's words (SCENARIOS-DC1 OBJ5), written by the rules crate's tests: its title (its name, else its file's) and its second line (its credit by credit_text, then ' · ' and its record's title line), one rule for the page, the app and the device. `titles`: a title as shown beside a credit naming its featured guests (SCENARIOS-CRED CRED.28, title_shown): only the bracket naming a guest the credit features goes.",
            cases,
            titles,
        };
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shared/track-names.json");
        let json = serde_json::to_string_pretty(&table).unwrap() + "\n";
        let kept = std::fs::read_to_string(&path).unwrap_or_default().replace('\r', "");
        if kept != json {
            std::fs::write(&path, &json).unwrap();
            panic!("shared/track-names.json was not the table's written form: written now, commit it");
        }
    }

    /// The names alone, as a credit with no phrase.
    fn plain<'a>(names: &[&'a str]) -> Vec<(&'a str, Option<&'a str>)> {
        names.iter().map(|n| (*n, None)).collect()
    }

    /// NAMES.24's formatter (its rules half; the surfaces are DC3's SPLIT): every artist named, "A & B", "A, B & C", one alone, a
    /// confirming source's own phrase as it gives it. Red first: a card names the album artist alone (records.rs's artist line).
    /// Its phrase rows rewritten for CRED.27 (a pin changed by design, Found item 24): the phrase is each entry's, printed after it,
    /// where it was one text for the whole credit; DC1a's rows stand as the no-phrase case.
    #[test]
    fn one_formatter_names_a_records_artists() {
        assert_eq!(credit_text(&plain(&["Commodo", "Alfa Mist"])), "Commodo & Alfa Mist");
        assert_eq!(credit_text(&plain(&["Commodo", "Alfa Mist", "Anz"])), "Commodo, Alfa Mist & Anz");
        assert_eq!(credit_text(&plain(&["Secede", "Kettel"])), "Secede & Kettel");
        assert_eq!(credit_text(&plain(&["Glass Harbour"])), "Glass Harbour");
        assert_eq!(credit_text(&[]), "");
        assert_eq!(credit_text(&plain(&["Commodo", " ", "Alfa Mist"])), "Commodo & Alfa Mist", "an empty name is no artist");
        assert_eq!(credit_text(&[("Commodo", Some("x")), ("Alfa Mist", None)]), "Commodo x Alfa Mist");
        assert_eq!(credit_text(&[("Commodo", Some("  ")), ("Alfa Mist", None)]), "Commodo & Alfa Mist", "an empty phrase is none");
    }

    /// The word "and" between two artists prints as "&" (0.19.9, the owner: "ampersand over the word and, but any other word should
    /// be as the tags"): "and", "And", "AND", with or without a comma before it ("Sarathy Korwar And Upaj Collective"). Every other
    /// phrase as given; a name holding the word is a name, never split here.
    #[test]
    fn the_word_and_prints_as_an_ampersand() {
        let two = |phrase: &'static str| credit_text(&[("Sarathy Korwar", Some(phrase)), ("Upaj Collective", None)]);
        assert_eq!(two("And"), "Sarathy Korwar & Upaj Collective");
        assert_eq!(two("and"), "Sarathy Korwar & Upaj Collective");
        assert_eq!(two("AND"), "Sarathy Korwar & Upaj Collective");
        assert_eq!(two(", and"), "Sarathy Korwar & Upaj Collective");
        assert_eq!(two("with"), "Sarathy Korwar with Upaj Collective", "another word as the tags write it");
        assert_eq!(two("x"), "Sarathy Korwar x Upaj Collective");
        assert_eq!(two("feat."), "Sarathy Korwar feat. Upaj Collective");
        assert_eq!(two("y"), "Sarathy Korwar y Upaj Collective", "another language's word as written");
        assert_eq!(credit_text(&plain(&["Simon and Garfunkel"])), "Simon and Garfunkel", "a name holding the word stays the name");
    }

    /// FINDINGS-SF §3.2: a comma joins two names as a comma does, with no space before it. A credit whose source gives ", " between two
    /// of its artists (MusicBrainz's join phrase, kept trimmed as ",") prints "Rowan Fell, Oda Brenn & Tamsin Kell", never
    /// "Rowan Fell , Oda Brenn & Tamsin Kell"; a phrase that begins with a comma (", and") likewise; every other phrase keeps a space on
    /// each side. Red first: every phrase was printed with a space on both sides, a comma too (30 records on 2026-12-03).
    #[test]
    fn a_comma_takes_no_space_before_it() {
        let three = |first: &'static str, second: Option<&'static str>| credit_text(&[("Rowan Fell", Some(first)), ("Oda Brenn", second), ("Tamsin Kell", None)]);
        assert_eq!(three(",", Some("&")), "Rowan Fell, Oda Brenn & Tamsin Kell");
        assert_eq!(credit_text(&[("Rowan Fell", Some(", ")), ("Oda Brenn", None)]), "Rowan Fell, Oda Brenn", "as MusicBrainz gives it");
        // Changed by design (0.19.9, the word "and" prints as "&"): was "Rowan Fell, and Oda Brenn".
        assert_eq!(credit_text(&[("Rowan Fell", Some(", and")), ("Oda Brenn", None)]), "Rowan Fell & Oda Brenn");
        assert_eq!(three(",", None), "Rowan Fell, Oda Brenn & Tamsin Kell", "its own join after it");
        assert_eq!(three("&", Some("x")), "Rowan Fell & Oda Brenn x Tamsin Kell", "every other phrase keeps its spaces");
    }

    /// CRED.27: the printed phrase is the hand's, then the files', then a source's (rows (q1)-(q8), and the no-phrase case), and
    /// `credit_text` prints each entry's: the files' real phrase between the same artists first; a separator never printed (MusicBrainz's
    /// then); the files naming other artists than the credit give none; MATCH.11's hand split keeps its printed phrase. The rows are
    /// written to shared/credit-texts.json for the page's and the device's tests. Never a separator printed; never a files' phrase where
    /// the files name other artists; never the hand split's phrase replaced. Red first: `credit_text` took one phrase for the whole
    /// credit (rules/names.rs:117).
    #[test]
    fn the_printed_phrase_is_the_hands_then_the_files_then_a_sources() {
        #[derive(serde::Serialize)]
        struct Row {
            row: &'static str,
            says: &'static str,
            names: Vec<&'static str>,
            hand: Option<&'static str>,
            files: Option<&'static str>,
            files_name_the_same: bool,
            sources: Vec<&'static str>,
            roles: Vec<&'static str>,
            text: String,
        }
        // Each row: the credit's two names, their roles, the phrase each place offers between them, the text.
        let rows: Vec<(&'static str, &'static str, [&'static str; 2], [&'static str; 2], Option<&'static str>, Option<&'static str>, bool, Vec<&'static str>, &'static str)> = vec![
            ("q1", "Night Signals 5: the files' \"&\" (a real phrase, the same artists), MusicBrainz's \"x\", Discogs' \"&\"", ["Rowan Fell", "Oda Brenn"], ["main", "main"], None, Some("&"), true, vec!["x", "&"], "Rowan Fell & Oda Brenn"),
            ("q2", "Night Signals 3: the files' \"/\" (a separator: none), MusicBrainz's \"&\"", ["Rowan Fell", "Oda Brenn"], ["main", "main"], None, Some("/"), true, vec!["&"], "Rowan Fell & Oda Brenn"),
            ("q3", "Night Signals 6: the files' \";\" (none), MusicBrainz's \"&\"", ["Rowan Fell", "Oda Brenn"], ["main", "main"], None, Some(";"), true, vec!["&"], "Rowan Fell & Oda Brenn"),
            ("q4", "Night Signals 4: the files' \"ft.\", MusicBrainz's \"feat.\"", ["Rowan Fell", "Oda Brenn"], ["main", "featuring"], None, Some("ft."), true, vec!["feat."], "Rowan Fell ft. Oda Brenn"),
            ("q5", "Deep Harbour 1: the files' \"/\" only", ["Commodo", "Alfa Mist"], ["main", "main"], None, Some("/"), true, vec![], "Commodo & Alfa Mist"),
            ("q6", "the files name fewer artists than the credit (\"Rowan Fell\" for two): no files' phrase; a confirming source's", ["Rowan Fell", "Oda Brenn"], ["main", "main"], None, Some("x"), false, vec!["with"], "Rowan Fell with Oda Brenn"),
            ("q6b", "as (q6) with no source's phrase: credit_text's own", ["Rowan Fell", "Oda Brenn"], ["main", "main"], None, Some("x"), false, vec![], "Rowan Fell & Oda Brenn"),
            ("q7", "MATCH.11's split of \"Commodo & Alfa Mist\" by hand: the printed \"&\" it keeps", ["Commodo", "Alfa Mist"], ["main", "main"], Some("&"), Some("/"), true, vec!["x"], "Commodo & Alfa Mist"),
            ("q8", "Harbour's record: the files' album line's \"feat.\", MusicBrainz's \" feat. \"", ["Rowan Fell", "Tamsin Kell"], ["main", "featuring"], None, Some("feat."), true, vec!["feat."], "Rowan Fell feat. Tamsin Kell"),
            ("q9", "MusicBrainz's \", \" (kept as \",\"), the files giving none: a comma takes no space before it", ["Rowan Fell", "Oda Brenn"], ["main", "main"], None, None, true, vec![","], "Rowan Fell, Oda Brenn"),
        ];
        let mut written = Vec::new();
        for (row, says, names, roles, hand, files, same, sources, text) in rows {
            let phrase = phrase_of(hand, files, same, &sources);
            let got = credit_text(&[(names[0], phrase), (names[1], None)]);
            assert_eq!(got, text, "({row}) {says}");
            written.push(Row { row, says, names: names.to_vec(), hand, files, files_name_the_same: same, sources, roles: roles.to_vec(), text: got });
        }
        assert_eq!(credit_text(&[("Anz", None), ("Commodo", None), ("Alfa Mist", None)]), "Anz, Commodo & Alfa Mist", "no phrase: its own join");
        assert_eq!(credit_text(&[("Rowan Fell", Some("/")), ("Oda Brenn", None)]), "Rowan Fell & Oda Brenn", "a separator never printed");
        #[derive(serde::Serialize)]
        struct Table {
            about: &'static str,
            rows: Vec<Row>,
        }
        let table = Table {
            about: "A credit's printed phrases (SCENARIOS-CRED CRED.27), written by the rules crate's tests: the phrase between two entries is the hand's, then the files' (the same artists, a real phrase, never a separator), then the first confirming source's, else credit_text's own join; the text credit_text prints.",
            rows: written,
        };
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shared/credit-texts.json");
        let json = serde_json::to_string_pretty(&table).unwrap() + "\n";
        let kept = std::fs::read_to_string(&path).unwrap_or_default().replace('\r', "");
        if kept != json {
            std::fs::write(&path, &json).unwrap();
            panic!("shared/credit-texts.json was not the table's written form: written now, commit it");
        }
    }

    /// CRED.28: a title shows trimmed where its credit names its guest, and stays whole otherwise: "Harbour (feat. Tamsin Kell)" by
    /// "Rowan Fell feat. Tamsin Kell" shows "Harbour"; "Sloth (feat. Oda Brenn) [Live]" shows "Sloth [Live]"; "Song (feat. Friends)"
    /// (a placeholder: no featured credit) and "Tide (feat. Oda Brenn)" (a hand's split naming Rowan Fell alone) stay whole; no other
    /// bracket trimmed. Never a stored title cut (the formatter is display only); never a title trimmed where the credit doesn't name
    /// that guest. Red first: titles show whole everywhere.
    #[test]
    fn a_title_shows_trimmed_where_its_credit_names_the_guest() {
        for (title, featured, shown) in TITLE_ROWS {
            assert_eq!(title_shown(title, featured), *shown, "{title:?} beside {featured:?}");
        }
    }

    /// CRED.28's rows (title, the credit's featured names, as shown), written to shared/track-names.json's `titles` by OBJ5's test.
    const TITLE_ROWS: &[(&str, &[&str], &str)] = &[
        ("Harbour (feat. Tamsin Kell)", &["Tamsin Kell"], "Harbour"),
        ("Sloth (feat. Oda Brenn) [Live]", &["Oda Brenn"], "Sloth [Live]"),
        // "Friends" is F54's placeholder: no featured credit, so the title stays whole.
        ("Song (feat. Friends)", &[], "Song (feat. Friends)"),
        ("Tide (feat. Oda Brenn)", &[], "Tide (feat. Oda Brenn)"),
        // A guest the credit doesn't name.
        ("Tide (feat. Oda Brenn)", &["Tamsin Kell"], "Tide (feat. Oda Brenn)"),
        // Square brackets too; every other part kept.
        ("Night (Remix) [feat. Oda Brenn]", &["oda brenn"], "Night (Remix)"),
        ("Harbour (Featuring Tamsin Kell)", &["Tamsin Kell"], "Harbour"),
        // A featured part one name, whole.
        ("Embrace (feat. Kerys Lae & Loïc Brenn)", &["Kerys Lae & Loïc Brenn"], "Embrace"),
    ];

    #[test]
    fn loosely_accents_brackets_feat_and_the_count_for_nothing() {
        assert_eq!(loose("Beyoncé feat. Jay-Z"), "beyonce");
        assert_eq!(loose("The Wall (Remastered 2011)"), "wall");
        assert_eq!(loose("Simon & Garfunkel"), "simonandgarfunkel");
        assert_eq!(loose("The The"), "the", "a name that is only \"the\" keeps it");
        assert_eq!(loose("(Untitled)"), "untitled", "nothing but brackets: its own key");
    }
}
