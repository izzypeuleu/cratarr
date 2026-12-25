//! Writing tags into a track without touching its audio (decision 0053's way, shared by the covers inside the files
//! and the tempo): the track is written to a copy first, the copy's audio compared byte for byte with the original's,
//! and only then put in the original's place. FLAC and MP3 only (the library's formats).

use std::path::Path;

use anyhow::{Context, Result, bail};
use lofty::tag::{ItemKey, Tag};

use crate::turn::Turn;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Flac,
    Mp3,
}

/// Rewrites a track's tag with `edit` (its main tag, made where it has none), through a copy whose audio must be the
/// original's; `check` looks at the written copy before it takes the original's place.
pub fn rewrite(turn: &Turn, track: &Path, edit: impl FnOnce(&mut Tag), check: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    rewrite_named(turn, track, edit, &[], check)
}

/// As [`rewrite`], and fields lofty has no key for set by their name (0.15, decision 0097: a style as Vorbis `STYLE`,
/// ID3v2 `TXXX:STYLE`, as the reader reads them): each named field's values replaced (none: the field gone).
pub fn rewrite_named(_: &Turn, track: &Path, edit: impl FnOnce(&mut Tag), by_name: &[(String, Vec<String>)], check: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    use lofty::config::{ParseOptions, WriteOptions};
    use lofty::ogg::OggPictureStorage;
    use lofty::prelude::*;
    let kind = match track.extension().and_then(|x| x.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("flac") => Kind::Flac,
        Some("mp3") => Kind::Mp3,
        _ => bail!("only FLAC and MP3 tracks are written to"),
    };
    // What the file is, by its content: a ".flac" that is not one is refused in words (seen on the sample: two).
    let named = if kind == Kind::Flac { "FLAC" } else { "MP3" };
    let content = lofty::probe::Probe::open(track)
        .with_context(|| format!("reading {}", track.display()))?
        .guess_file_type()
        .ok()
        .and_then(|p| p.file_type());
    match content {
        Some(lofty::file::FileType::Flac) if kind == Kind::Flac => {}
        Some(lofty::file::FileType::Mpeg) if kind == Kind::Mp3 => {}
        Some(other) => bail!("not a {named} file: it holds {other:?} audio"),
        None => bail!("not a file Cratarr can read as {named}"),
    }
    // The audio, compared as a fingerprint read a piece at a time (0.13: a whole file in memory took 300 MB for an
    // hour-long track, in a server given 768 MB).
    let before = audio_print(track, kind)?.with_context(|| format!("not a {named} file Cratarr can read: its audio could not be found"))?;
    // The copy keeps the track's extension: the tag reader knows a file's format by it. Hidden: no walk takes it for a
    // track.
    let stem = track.file_stem().and_then(|n| n.to_str()).unwrap_or("track");
    let ext = track.extension().and_then(|x| x.to_str()).unwrap_or("");
    let copy = track.with_file_name(format!(".{stem}.cratarr-tags.{ext}"));
    // Every way out but the copy taking the track's place takes the copy away (0053's copy): one left behind is a full-size
    // hidden file that nothing sweeps.
    let written = (|| -> Result<()> {
        std::fs::copy(track, &copy).with_context(|| format!("copying {}", track.display()))?;
        // Only what `edit` changed is written (0.13): `edit` sees the format's own tag as lofty's generic one, and
        // the fields of each key it changed are replaced in the format's own tag; every other field stays as it was.
        // Through the generic tag alone, every field lofty has no key for was dropped (Vorbis STYLE,
        // MUSICBRAINZ_ALBUMTYPE, RELEASESTATUS…), and a key's second spelling folded into its first (ORIGINALYEAR into
        // ORIGINALDATE).
        let options = ParseOptions::new().read_properties(false);
        match kind {
            Kind::Flac => {
                let mut file = lofty::flac::FlacFile::read_from(&mut std::fs::File::open(&copy)?, options).with_context(|| format!("not a {named} file Cratarr can read"))?;
                let mut own = file.remove_vorbis_comments().unwrap_or_default();
                // lofty keeps a FLAC's pictures on the file, not in its comments: left there, `edit` could only ever add one
                // beside them, and an Undo never take one out. In the comments they go back with them, changed or not.
                for (picture, info) in file.remove_pictures() {
                    own.insert_picture(picture, Some(info))?;
                }
                let (_, before) = own.clone().split_tag();
                let mut after = before.clone();
                edit(&mut after);
                let mut comments = vorbis_edited(own, &before, &after)?;
                for (name, values) in by_name {
                    let key = name.to_ascii_uppercase();
                    comments.remove(&key).for_each(drop);
                    for v in values {
                        comments.push(key.clone(), v.clone());
                    }
                }
                file.set_vorbis_comments(comments);
                file.save_to_path(&copy, WriteOptions::default())?;
            }
            Kind::Mp3 => {
                let mut file = lofty::mpeg::MpegFile::read_from(&mut std::fs::File::open(&copy)?, options).with_context(|| format!("not a {named} file Cratarr can read"))?;
                let own = file.remove_id3v2().unwrap_or_default();
                let (_, before) = own.clone().split_tag();
                let mut after = before.clone();
                edit(&mut after);
                let mut tag = id3_edited(own, &before, &after);
                for (name, values) in by_name {
                    use lofty::id3::v2::{ExtendedTextFrame, Frame};
                    let key = name.to_ascii_uppercase();
                    tag.retain(|f| !matches!(f, Frame::UserText(t) if t.description.eq_ignore_ascii_case(&key)));
                    // One frame, its values as the reader splits them.
                    if !values.is_empty() {
                        tag.insert(Frame::UserText(ExtendedTextFrame::new(lofty::TextEncoding::UTF8, key.clone(), values.join("; "))));
                    }
                }
                file.set_id3v2(tag);
                file.save_to_path(&copy, WriteOptions::default())?;
            }
        }
        if audio_print(&copy, kind)?.context("its audio could not be found after writing")? != before {
            bail!("writing the tag would have changed the audio");
        }
        check(&copy)?;
        // On disk before it takes the track's place (0053's copy): a rename can reach the disk before the data, and a power
        // cut then leaves an empty track. Opened to write: Windows flushes only a handle that may write.
        std::fs::OpenOptions::new().write(true).open(&copy)?.sync_all()?;
        let was = std::fs::metadata(track)?;
        // The track's owner kept where Cratarr may give a file away (0053's copy is Cratarr's own until then): tried, never
        // required. Given before the permissions are set, which a change of owner can clear.
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            std::os::unix::fs::chown(&copy, Some(was.uid()), Some(was.gid())).ok();
        }
        std::fs::set_permissions(&copy, was.permissions())?;
        std::fs::rename(&copy, track)?;
        Ok(())
    })();
    if written.is_err() {
        std::fs::remove_file(&copy).ok();
    }
    written
}

/// Lidarr's second Vorbis field for the release type.
const ALBUMTYPE: &str = "MUSICBRAINZ_ALBUMTYPE";

/// The keys an edit changed: each whose values differ before and after.
fn changed_keys(before: &Tag, after: &Tag) -> Vec<ItemKey> {
    let values = |t: &Tag, k: ItemKey| t.items().filter(|i| i.key() == k).map(|i| i.value().clone()).collect::<Vec<_>>();
    let mut out: Vec<ItemKey> = Vec::new();
    for k in before.items().chain(after.items()).map(|i| i.key()) {
        if !out.contains(&k) && values(before, k) != values(after, k) {
            out.push(k);
        }
    }
    out
}

/// A FLAC's own comments with what an edit changed: every field of a changed key goes, however it is spelled, and the
/// edited values come in under the key's own name; the pictures replaced where they changed.
fn vorbis_edited(mut own: lofty::ogg::tag::VorbisComments, before: &Tag, after: &Tag) -> Result<lofty::ogg::tag::VorbisComments> {
    use lofty::ogg::OggPictureStorage;
    use lofty::tag::{ItemValue, TagType};
    let changed = changed_keys(before, after);
    let gone: Vec<String> = own
        .items()
        .map(|(k, _)| k)
        .filter(|k| ItemKey::from_key(TagType::VorbisComments, k).is_some_and(|i| changed.contains(&i)))
        .map(str::to_string)
        .collect();
    for k in gone {
        own.remove(&k).for_each(drop);
    }
    for item in after.items().filter(|i| changed.contains(&i.key())) {
        if let (Some(k), ItemValue::Text(v)) = (item.key().map_key(TagType::VorbisComments), item.value()) {
            own.push(k.to_string(), v.clone());
        }
    }
    // Lidarr's second field for the release type, which lofty has no key for, follows RELEASETYPE (0.13): one type,
    // however a player reads it.
    if changed.contains(&ItemKey::MusicBrainzReleaseType) {
        own.remove(ALBUMTYPE).for_each(drop);
        for item in after.items().filter(|i| i.key() == ItemKey::MusicBrainzReleaseType) {
            if let ItemValue::Text(v) = item.value() {
                own.push(ALBUMTYPE.to_string(), v.clone());
            }
        }
    }
    if before.pictures() != after.pictures() {
        own.remove_pictures();
        for p in after.pictures() {
            own.insert_picture(p.clone(), None)?;
        }
    }
    Ok(own)
}

/// An MP3's own ID3v2 tag with what an edit changed: every frame of a changed key goes (the pictures where they
/// changed), and the edited values come in as lofty makes their frames; every other frame stays as it was.
fn id3_edited(mut own: lofty::id3::v2::Id3v2Tag, before: &Tag, after: &Tag) -> lofty::id3::v2::Id3v2Tag {
    use lofty::id3::v2::Id3v2Tag;
    use lofty::prelude::*;
    use lofty::tag::TagType;
    let changed = changed_keys(before, after);
    let pictures = before.pictures() != after.pictures();
    let of_changed = |f: &lofty::id3::v2::Frame<'static>| {
        if f.id().as_str() == "APIC" {
            return pictures;
        }
        let mut one = Id3v2Tag::new();
        one.insert(f.clone());
        one.split_tag().1.items().any(|i| changed.contains(&i.key()))
    };
    own.retain(|f| !of_changed(f));
    let mut only = Tag::new(TagType::Id3v2);
    for item in after.items().filter(|i| changed.contains(&i.key())) {
        only.push_unchecked(item.clone());
    }
    if pictures {
        for p in after.pictures() {
            only.push_picture(p.clone());
        }
    }
    for f in Id3v2Tag::from(only) {
        own.insert(f);
    }
    own
}

/// A track's BPM tag as written (none: it has none).
pub fn bpm(track: &Path) -> Option<String> {
    let (tags, _) = cratarr_catalogue::tags::read(track).ok()?;
    tags.items.into_iter().find(|(_, name, _)| *name == Some("bpm")).map(|(_, _, v)| v)
}

/// Sets a track's BPM tag to `to` (none: removes it), a whole number as BPM tags are: ID3v2's TBPM (lofty's whole-number
/// key), Vorbis's BPM.
pub fn set_bpm(turn: &Turn, track: &Path, to: Option<u32>) -> Result<()> {
    rewrite(
        turn,
        track,
        |tag| {
            tag.remove_key(ItemKey::Bpm);
            tag.remove_key(ItemKey::IntegerBpm);
            if let Some(b) = to {
                let key = if tag.tag_type() == lofty::tag::TagType::Id3v2 { ItemKey::IntegerBpm } else { ItemKey::Bpm };
                tag.insert_text(key, b.to_string());
            }
        },
        |copy| {
            let got = bpm(copy).and_then(|v| v.trim().parse::<f64>().ok()).map(|b| b.round() as u32);
            if got != to {
                bail!("the BPM read back as {got:?}, not {to:?}");
            }
            Ok(())
        },
    )
}

/// Where a file's audio lies (`audio_of`'s bounds), read from its head and tail only: FLAC's frames after its metadata
/// blocks; MP3's frames between a leading ID3v2 tag and trailing APEv2 and ID3v1 tags.
fn audio_range(f: &mut std::fs::File, kind: Kind) -> std::io::Result<Option<(u64, u64)>> {
    use std::io::{Read, Seek, SeekFrom};
    let len = f.metadata()?.len();
    let mut head = [0u8; 10];
    f.seek(SeekFrom::Start(0))?;
    if f.read_exact(&mut head[..4]).is_err() {
        return Ok(None);
    }
    match kind {
        Kind::Flac => {
            if &head[..4] != b"fLaC" {
                return Ok(None);
            }
            let mut at = 4u64;
            loop {
                let mut h = [0u8; 4];
                f.seek(SeekFrom::Start(at))?;
                if f.read_exact(&mut h).is_err() {
                    return Ok(None);
                }
                at += 4 + u64::from(u32::from_be_bytes([0, h[1], h[2], h[3]]));
                if at > len {
                    return Ok(None);
                }
                if h[0] & 0x80 != 0 {
                    return Ok(Some((at, len)));
                }
            }
        }
        Kind::Mp3 => {
            let mut start = 0u64;
            if &head[..3] == b"ID3" {
                if f.read_exact(&mut head[4..10]).is_err() {
                    return Ok(None);
                }
                let size = head[6..10].iter().fold(0u64, |s, &x| (s << 7) | u64::from(x & 0x7f));
                start = 10 + size + if head[5] & 0x10 != 0 { 10 } else { 0 };
            }
            let mut end = len;
            let mut tail = [0u8; 32];
            if end >= 128 {
                f.seek(SeekFrom::Start(end - 128))?;
                f.read_exact(&mut tail[..3])?;
                if &tail[..3] == b"TAG" {
                    end -= 128;
                }
            }
            if end >= 32 {
                f.seek(SeekFrom::Start(end - 32))?;
                f.read_exact(&mut tail)?;
                if &tail[..8] == b"APETAGEX" {
                    let size = u64::from(u32::from_le_bytes([tail[12], tail[13], tail[14], tail[15]]));
                    let header = if tail[23] & 0x80 != 0 { 32 } else { 0 };
                    match end.checked_sub(size + header) {
                        Some(e) => end = e,
                        None => return Ok(None),
                    }
                }
            }
            Ok((start <= end).then_some((start, end)))
        }
    }
}

/// A file's audio as a fingerprint (SHA-256), read a piece at a time: none where its audio cannot be found.
pub(crate) fn audio_print(path: &Path, kind: Kind) -> Result<Option<[u8; 32]>> {
    use sha2::Digest;
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).with_context(|| format!("reading {}", path.display()))?;
    let Some((start, end)) = audio_range(&mut f, kind)? else { return Ok(None) };
    f.seek(SeekFrom::Start(start))?;
    let mut left = end - start;
    let mut hash = sha2::Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    while left > 0 {
        let take = left.min(buf.len() as u64) as usize;
        let n = f.read(&mut buf[..take])?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        left -= n as u64;
    }
    Ok(Some(hash.finalize().into()))
}

/// A file's audio, without its tags: FLAC's frames after its metadata blocks; MP3's frames between a leading ID3v2
/// tag and trailing APEv2 and ID3v1 tags.
#[cfg(test)]
pub(crate) fn audio_of(b: &[u8], kind: Kind) -> Option<&[u8]> {
    match kind {
        Kind::Flac => {
            if b.get(..4)? != b"fLaC" {
                return None;
            }
            let mut at = 4;
            loop {
                let head = b.get(at..at + 4)?;
                let len = u32::from_be_bytes([0, head[1], head[2], head[3]]) as usize;
                at += 4 + len;
                if head[0] & 0x80 != 0 {
                    return b.get(at..);
                }
            }
        }
        Kind::Mp3 => {
            let mut start = 0;
            if b.get(..3)? == b"ID3" {
                let h = b.get(..10)?;
                let size = h[6..10].iter().fold(0usize, |s, &x| (s << 7) | (x & 0x7f) as usize);
                start = 10 + size + if h[5] & 0x10 != 0 { 10 } else { 0 };
            }
            let mut end = b.len();
            if end >= 128 && &b[end - 128..end - 125] == b"TAG" {
                end -= 128;
            }
            if end >= 32 && &b[end - 32..end - 24] == b"APETAGEX" {
                let size = u32::from_le_bytes(b[end - 20..end - 16].try_into().ok()?) as usize;
                let header = if b[end - 9] & 0x80 != 0 { 32 } else { 0 };
                end = end.checked_sub(size + header)?;
            }
            b.get(start..end)
        }
    }
}

/// Small real tracks to write to: in `catalogue::tags`, below the gate (SPLIT-PLAN 3.2).

#[cfg(test)]
mod tests {
    use cratarr_catalogue::tags::fixtures::*;
    use super::*;

    #[test]
    fn the_audio_s_print_is_read_in_pieces_and_bounds_the_audio_as_the_whole_file_does() {
        use sha2::Digest;
        let d = dir("retag-print");
        let f = flac(&d, "one");
        let m = d.join("two.mp3");
        mp3(&m);
        for (t, kind) in [(&f, Kind::Flac), (&m, Kind::Mp3)] {
            let whole: [u8; 32] = sha2::Sha256::digest(audio_of(&std::fs::read(t).unwrap(), kind).unwrap()).into();
            assert_eq!(audio_print(t, kind).unwrap(), Some(whole), "{}", t.display());
        }
        // A ".flac" that is an MP3, and a file that is neither: refused in words, nothing written.
        let fake = d.join("three.flac");
        std::fs::copy(&m, &fake).unwrap();
        let before = std::fs::read(&fake).unwrap();
        let e = set_bpm(&crate::turn::Turn::for_tests(), &fake, Some(120)).unwrap_err().to_string();
        assert!(e.starts_with("not a FLAC file"), "{e}");
        let junk = d.join("four.mp3");
        std::fs::write(&junk, b"not audio at all").unwrap();
        let e = set_bpm(&crate::turn::Turn::for_tests(), &junk, Some(120)).unwrap_err().to_string();
        assert!(e.starts_with("not a"), "{e}");
        assert_eq!(std::fs::read(&fake).unwrap(), before, "untouched");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_bpm_is_written_read_back_and_removed_the_audio_untouched() {
        let d = dir("retag-bpm");
        let f = flac(&d, "one");
        let m = d.join("two.mp3");
        mp3(&m);
        for t in [&f, &m] {
            let before = std::fs::read(t).unwrap();
            set_bpm(&crate::turn::Turn::for_tests(), t, Some(170)).unwrap();
            assert_eq!(bpm(t).as_deref(), Some("170"), "{}", t.display());
            set_bpm(&crate::turn::Turn::for_tests(), t, Some(85)).unwrap();
            assert_eq!(bpm(t).as_deref(), Some("85"), "halved, one BPM tag: {}", t.display());
            set_bpm(&crate::turn::Turn::for_tests(), t, None).unwrap();
            assert_eq!(bpm(t), None, "{}", t.display());
            let kind = if t.extension().unwrap() == "flac" { Kind::Flac } else { Kind::Mp3 };
            assert_eq!(audio_of(&std::fs::read(t).unwrap(), kind), audio_of(&before, kind), "the audio as it was");
        }
        assert!(std::fs::read_dir(&d).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().starts_with('.')), "no copy left");
        std::fs::remove_dir_all(&d).ok();
    }

    /// A rewrite that fails once its copy is made takes the copy away (0053's copy): here the track gone while its copy is
    /// checked, and the track made a folder the copy cannot take the place of. A copy left behind is a full-size hidden file
    /// that nothing sweeps.
    #[test]
    fn a_rewrite_that_fails_leaves_no_copy_behind() {
        let d = dir("retag-failed");
        for (name, a_folder) in [("gone", false), ("folder", true)] {
            let f = d.join(format!("{name}.mp3"));
            mp3(&f);
            let r = rewrite(
                &crate::turn::Turn::for_tests(),
                &f,
                |tag| {
                    tag.insert_text(ItemKey::TrackTitle, "Changed".to_string());
                },
                |_| {
                    std::fs::remove_file(&f).unwrap();
                    if a_folder {
                        std::fs::create_dir(&f).unwrap();
                    }
                    Ok(())
                },
            );
            assert!(r.is_err(), "{name}: the copy cannot take the track's place");
            let left: Vec<_> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name()).filter(|n| n.to_string_lossy().starts_with('.')).collect();
            assert!(left.is_empty(), "{name}: {left:?} left behind");
        }
        std::fs::remove_dir_all(&d).ok();
    }

    /// A rewritten track keeps its owner (0053's copy is Cratarr's own until given the track's): the track given to another
    /// account first, which only a root run can do, so a root run is where this proves anything; elsewhere it returns at once.
    #[cfg(unix)]
    #[test]
    fn a_rewritten_track_keeps_its_owner() {
        use std::os::unix::fs::MetadataExt;
        let d = dir("retag-owner");
        let f = d.join("one.mp3");
        mp3(&f);
        if std::os::unix::fs::chown(&f, Some(4242), Some(4242)).is_err() {
            std::fs::remove_dir_all(&d).ok();
            return;
        }
        set_bpm(&crate::turn::Turn::for_tests(), &f, Some(120)).unwrap();
        let m = std::fs::metadata(&f).unwrap();
        assert_eq!((m.uid(), m.gid()), (4242, 4242), "the track's owner kept");
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn fields_lofty_has_no_key_for_are_kept() {
        use lofty::config::{ParseOptions, WriteOptions};
        use lofty::prelude::*;
        let d = dir("retag-keep");
        let f = flac(&d, "one");
        let read = |f: &Path| lofty::flac::FlacFile::read_from(&mut std::fs::File::open(f).unwrap(), ParseOptions::new()).unwrap();
        let mut file = read(&f);
        let mut vc = file.remove_vorbis_comments().unwrap_or_default();
        vc.push("STYLE".into(), "Dub Techno".into());
        vc.push("MUSICBRAINZ_ALBUMTYPE".into(), "album".into());
        vc.push("RELEASESTATUS".into(), "official".into());
        vc.push("ARTIST".into(), "Ott".into());
        vc.push("ORIGINALDATE".into(), "2010-05-03".into());
        vc.push("ORIGINALYEAR".into(), "2010".into());
        file.set_vorbis_comments(vc);
        file.save_to_path(&f, WriteOptions::default()).unwrap();
        set_bpm(&crate::turn::Turn::for_tests(), &f, Some(120)).unwrap();
        let vc = read(&f).remove_vorbis_comments().unwrap();
        for (k, v) in [("STYLE", "Dub Techno"), ("MUSICBRAINZ_ALBUMTYPE", "album"), ("RELEASESTATUS", "official"), ("ARTIST", "Ott"), ("BPM", "120")] {
            assert_eq!(vc.get(k), Some(v), "{k}");
        }
        // A key's two spellings stay apart, each as it was.
        assert_eq!(vc.get_all("ORIGINALDATE").collect::<Vec<_>>(), ["2010-05-03"]);
        assert_eq!(vc.get_all("ORIGINALYEAR").collect::<Vec<_>>(), ["2010"]);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn an_mp3_s_frames_lofty_does_not_map_are_kept() {
        use lofty::config::{ParseOptions, WriteOptions};
        use lofty::prelude::*;
        let d = dir("retag-keep-mp3");
        let m = d.join("two.mp3");
        mp3(&m);
        let read = |m: &Path| lofty::mpeg::MpegFile::read_from(&mut std::fs::File::open(m).unwrap(), ParseOptions::new()).unwrap();
        let mut file = read(&m);
        let mut tag = file.remove_id3v2().unwrap_or_default();
        tag.insert_user_text("Fancy Field".into(), "kept".into());
        tag.insert_user_text("MusicBrainz Album Status".into(), "official".into());
        tag.set_artist("Ott".into());
        file.set_id3v2(tag);
        file.save_to_path(&m, WriteOptions::default()).unwrap();
        set_bpm(&crate::turn::Turn::for_tests(), &m, Some(120)).unwrap();
        let tag = read(&m).remove_id3v2().unwrap();
        assert_eq!(tag.get_user_text("Fancy Field"), Some("kept"));
        assert_eq!(tag.get_user_text("MusicBrainz Album Status"), Some("official"));
        assert_eq!(tag.artist().as_deref(), Some("Ott"));
        assert_eq!(bpm(&m).as_deref(), Some("120"));
        std::fs::remove_dir_all(&d).ok();
    }
}

