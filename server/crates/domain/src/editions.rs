//! Which edition's page is a record's (BC-7, docs/reference/spec/outside-sources.md): a Bandcamp album page MusicBrainz lists on a
//! release is that release's record's, never another edition's; a page at the release group's level (the group's own, or gathered
//! from its releases) is a record's only where the group holds exactly one. Nothing is chosen between two. Pure: the reader hands the
//! pages it read (each an album page as `bandcamp::album_page` gives it), the answer goes out.

/// The Bandcamp album page a record gets from MusicBrainz's links: `own`, the page its own release lists (none for a record held
/// by its release group alone, or a release listing none); `group`, every page its release group holds (its own and each release's,
/// in any order, a page listed twice counted once). Its own release's where it lists one; else the group's one page where it holds
/// exactly one; else none.
pub fn edition_page(own: Option<&str>, group: &[String]) -> Option<String> {
    if let Some(own) = own {
        return Some(own.to_string());
    }
    let mut pages: Vec<&String> = Vec::new();
    for p in group {
        if !pages.contains(&p) {
            pages.push(p);
        }
    }
    match pages.as_slice() {
        [one] => Some((*one).clone()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHEN_CAN: &str = "https://artist.bandcamp.com/album/when-can";
    const DELUXE: &str = "https://artist.bandcamp.com/album/when-can-deluxe-edition";
    const X: &str = "https://artist.bandcamp.com/album/x";

    /// BC-7's vectors: the 2012 release links when-can, the 2024 release the deluxe edition. Each release's record keeps its own;
    /// a record held by the group alone gets neither (nothing chosen between two); a group of one page gives it to every record
    /// whose release lists none; a page listed by the group and a release is one page.
    #[test]
    fn a_groups_bandcamp_page_belongs_to_one_edition() {
        let both = [DELUXE.to_string(), WHEN_CAN.to_string()];
        let one = [X.to_string()];
        let twice = [X.to_string(), X.to_string()];
        let cases: [(&str, Option<&str>, &[String], Option<&str>); 7] = [
            ("the 2012 release's own", Some(WHEN_CAN), &both, Some(WHEN_CAN)),
            ("the 2024 release's own", Some(DELUXE), &both, Some(DELUXE)),
            ("the group's record, two pages: none chosen", None, &both, None),
            ("a release listing none, two pages in its group: none", None, &both, None),
            ("a release listing none, one page in its group: that one", None, &one, Some(X)),
            ("one page listed twice is one page", None, &twice, Some(X)),
            ("no page anywhere", None, &[], None),
        ];
        for (what, own, group, want) in cases {
            assert_eq!(edition_page(own, group).as_deref(), want, "{what}");
        }
    }
}
