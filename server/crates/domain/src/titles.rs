//! A track's shown title (decision 0110: linked by id = named by it; SCENARIOS-MN MN.1).

/// The title of the one work a track is linked to, where its record is classical and that work's title is read: `works` are the
/// track's works, each with its title where read. None for a medley (two works or more: 0110's recording half names it), a record
/// that isn't classical, or a work not read yet.
pub fn movement_title<'a>(classical: bool, works: &[(&'a str, Option<&'a str>)]) -> Option<(&'a str, &'a str)> {
    match works {
        [(work, Some(title))] if classical && !title.trim().is_empty() => Some((*work, *title)),
        _ => None,
    }
}

/// The title every view shows: the linked work's where there is one, else the file's (0110: the link names it, not its source).
pub fn shown_title<'a>(work: Option<&'a str>, file: &'a str) -> &'a str {
    work.unwrap_or(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MN.1: a classical record's track linked to exactly one work whose title is read is named by it; a medley, a record that
    /// isn't classical, a work not read yet, none; the shown title is the work's where there is one, else the file's.
    #[test]
    fn a_movement_is_named_by_musicbrainz() {
        let part = "Concerto for Piano and Orchestra no. 2 in B-flat major, op. 83: III. Andante – Più adagio";
        let file = "Piano Concerto no. 2 in B-flat major, op. 83: III. Andante";
        assert_eq!(movement_title(true, &[("w-3", Some(part))]), Some(("w-3", part)));
        assert_eq!(movement_title(true, &[("w-1", Some("Sonata: I. Allegro")), ("w-2", Some("Sonata: II. Adagio"))]), None, "a medley");
        assert_eq!(movement_title(true, &[("w-1", Some("Sonata: I. Allegro")), ("w-2", None)]), None, "a medley, one title not read");
        assert_eq!(movement_title(false, &[("w-3", Some(part))]), None, "a record that isn't classical");
        assert_eq!(movement_title(true, &[("w-3", None)]), None, "its title not read yet");
        assert_eq!(movement_title(true, &[("w-3", Some(" "))]), None, "an empty title names nothing");
        assert_eq!(movement_title(true, &[]), None);
        assert_eq!(shown_title(Some(part), file), part);
        assert_eq!(shown_title(None, file), file);
    }
}
