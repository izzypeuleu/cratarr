//! Covers inside the files and next to them (the owner, 2026-10-19: "I want the already existing cover art to be
//! embedded as well as saved next to the content files of an album"). Before Keep or Replace moves an album into
//! Music (decision 0013), its folder is made so: a cover file from the picture inside a track when it has none, and
//! the folder's cover inside each track that has no picture. Done in the album's own folder, so the cover file moves
//! with it and an Undo takes it back too.
//!
//! The audio is never touched: a track is written to a copy first, the copy's audio compared byte for byte with the
//! original's, and only then put in the original's place. FLAC and MP3 only (the library's formats); any other track
//! is left as it is, and said so.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::turn::Turn;

/// What was done to an album's folder.
#[derive(Debug, Default)]
pub struct Done {
    /// The cover file written, where the folder had none.
    pub cover_file: Option<PathBuf>,
    /// The tracks that got the cover inside.
    pub embedded: Vec<PathBuf>,
    /// The tracks without a picture left as they were, and why.
    pub left: Vec<(PathBuf, String)>,
}

/// An album's tracks: their extensions.
const AUDIO: [&str; 9] = ["flac", "mp3", "m4a", "ogg", "opus", "wav", "aiff", "aif", "alac"];

/// Makes an album's folder hold its cover twice: as a file next to its tracks and inside each of them. Changes
/// nothing when there is no cover anywhere.
pub fn complete(turn: &Turn, dir: &Path) -> Result<Done> {
    let mut done = Done::default();
    let tracks = tracks_under(dir);
    if tracks.is_empty() {
        return Ok(done);
    }
    let cover = match cratarr_media::serve::art::cover_file(dir) {
        Some(file) => file,
        None => {
            // No cover file: the picture inside the first track that has one.
            let Some((mime, data)) = tracks.iter().find_map(|t| cratarr_media::serve::art::embedded(t)) else { return Ok(done) };
            let ext = match mime.as_str() {
                "image/png" => "png",
                "image/webp" => "webp",
                "image/gif" => "gif",
                _ => "jpg",
            };
            let file = dir.join(format!("cover.{ext}"));
            write_new(&file, &data)?;
            done.cover_file = Some(file.clone());
            file
        }
    };
    let data = std::fs::read(&cover).with_context(|| format!("reading {}", cover.display()))?;
    let mime = cratarr_media::serve::art::sniff(&data);
    for t in tracks {
        if cratarr_media::serve::art::embedded(&t).is_some() {
            continue;
        }
        match embed(turn, &t, &data, mime) {
            Ok(()) => done.embedded.push(t),
            Err(e) => done.left.push((t, format!("{e:#}"))),
        }
    }
    Ok(done)
}

/// An album's audio files (`tracks_under`), for what comes with a Replace.
pub fn tracks_of(dir: &Path) -> Vec<PathBuf> {
    tracks_under(dir)
}

/// A cover file written (over one of that name): a cover changed by hand.
pub fn write_file(_: &Turn, path: &Path, data: &[u8]) -> Result<()> {
    if path.exists() {
        std::fs::remove_file(path).with_context(|| format!("replacing {}", path.display()))?;
    }
    write_new(path, data)
}

/// Whether a picture goes inside `track` (`replace`): FLAC and MP3 carry one; any other track is left as it is.
pub fn carries(track: &Path) -> bool {
    track.extension().and_then(|x| x.to_str()).is_some_and(|x| matches!(x.to_ascii_lowercase().as_str(), "flac" | "mp3"))
}

/// The front cover inside each FLAC and MP3 track replaced by this picture (`None`: taken out), the audio untouched
/// (crate::retag); a cover changed by hand, or that change undone. The tracks left as they were, and why.
pub fn replace(turn: &Turn, tracks: &[PathBuf], picture: Option<(&[u8], &str)>) -> Vec<(PathBuf, String)> {
    use lofty::picture::{MimeType, Picture, PictureType};
    let mut left = Vec::new();
    for t in tracks {
        if !carries(t) {
            continue;
        }
        let done = crate::retag::rewrite(
            turn,
            t,
            |tag| {
                tag.remove_picture_type(PictureType::CoverFront);
                if let Some((data, mime)) = picture {
                    tag.push_picture(Picture::unchecked(data.to_vec()).pic_type(PictureType::CoverFront).mime_type(MimeType::from_str(mime)).build());
                }
            },
            |copy| {
                if let Some((data, _)) = picture
                    && cratarr_media::serve::art::embedded(copy).is_none_or(|(_, b)| b != data)
                {
                    bail!("the picture could not be read back");
                }
                Ok(())
            },
        );
        if let Err(e) = done {
            left.push((t.clone(), format!("{e:#}")));
        }
    }
    left
}

/// The album's audio files, in its folder and any folders in it (a disc each), in name order.
fn tracks_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else { continue };
        for e in entries.filter_map(|e| e.ok()) {
            let p = e.path();
            // A hidden file is no track (a copy being written is one).
            if e.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                todo.push(p);
            } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| AUDIO.contains(&x.to_ascii_lowercase().as_str())) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// A new file (never over one), readable by the library's group as its other files are.
fn write_new(path: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(path).with_context(|| format!("writing {}", path.display()))?;
    f.write_all(data)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o664))?;
    }
    Ok(())
}

/// The picture inside one track, its front cover: through a copy whose audio must be the original's, byte for byte
/// (crate::retag).
fn embed(turn: &Turn, track: &Path, data: &[u8], mime: &str) -> Result<()> {
    use lofty::picture::{MimeType, Picture, PictureType};
    crate::retag::rewrite(
        turn,
        track,
        |tag| tag.push_picture(Picture::unchecked(data.to_vec()).pic_type(PictureType::CoverFront).mime_type(MimeType::from_str(mime)).build()),
        |copy| {
            if cratarr_media::serve::art::embedded(copy).is_none() {
                bail!("the picture could not be read back");
            }
            Ok(())
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use cratarr_catalogue::tags::fixtures::*;
    use crate::retag::{Kind, audio_of};

    fn jpeg(path: &Path) -> Vec<u8> {
        let img = image::RgbImage::from_fn(64, 64, |x, y| image::Rgb([x as u8 * 4, y as u8 * 4, 128]));
        let mut out = std::io::Cursor::new(Vec::new());
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&img).unwrap();
        std::fs::write(path, out.get_ref()).unwrap();
        out.into_inner()
    }

    /// Whether a FLAC holds a PICTURE metadata block (type 6).
    fn has_picture_block(b: &[u8]) -> bool {
        let mut at = 4;
        loop {
            let head = &b[at..at + 4];
            if head[0] & 0x7f == 6 {
                return true;
            }
            at += 4 + u32::from_be_bytes([0, head[1], head[2], head[3]]) as usize;
            if head[0] & 0x80 != 0 {
                return false;
            }
        }
    }

    #[test]
    fn the_folders_cover_goes_inside_each_track_without_a_picture_the_audio_untouched() {
        let d = dir("inside");
        let one = flac(&d, "01");
        let two = d.join("02.mp3");
        mp3(&two);
        let cover = jpeg(&d.join("cover.jpg"));
        let audio = [audio_of(&std::fs::read(&one).unwrap(), Kind::Flac).unwrap().to_vec(), audio_of(&std::fs::read(&two).unwrap(), Kind::Mp3).unwrap().to_vec()];
        let done = complete(&crate::turn::Turn::for_tests(), &d).unwrap();
        assert!(done.cover_file.is_none(), "the folder had one");
        assert_eq!(done.embedded.len(), 2, "{:?}", done.left);
        for (t, kind, a) in [(&one, Kind::Flac, &audio[0]), (&two, Kind::Mp3, &audio[1])] {
            let b = std::fs::read(t).unwrap();
            assert_eq!(audio_of(&b, kind).unwrap(), a.as_slice(), "the audio as it was");
            assert_eq!(cratarr_media::serve::art::embedded(t).unwrap().1, cover, "the folder's cover inside");
        }
        assert!(has_picture_block(&std::fs::read(&one).unwrap()), "FLAC's own picture block");
        assert!(std::fs::read(&two).unwrap().ends_with(&{
            let mut v1 = vec![0u8; 128];
            v1[..3].copy_from_slice(b"TAG");
            v1[3..8].copy_from_slice(b"Title");
            v1
        }), "the ID3v1 tag kept");
        assert!(!std::fs::read_dir(&d).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().contains(".cratarr-cover")), "no copy left");
        // Done again: nothing more to do.
        let again = complete(&crate::turn::Turn::for_tests(), &d).unwrap();
        assert!(again.embedded.is_empty() && again.cover_file.is_none());
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_cover_changed_by_hand_replaces_the_picture_inside_and_undone_comes_back() {
        let d = dir("replace");
        let one = flac(&d, "01");
        let two = d.join("02.mp3");
        mp3(&two);
        let old = jpeg(&d.join("cover.jpg"));
        complete(&crate::turn::Turn::for_tests(), &d).unwrap();
        let audio = audio_of(&std::fs::read(&one).unwrap(), Kind::Flac).unwrap().to_vec();
        let new = {
            let img = image::RgbImage::from_fn(32, 32, |x, _| image::Rgb([x as u8 * 8, 10, 200]));
            let mut out = std::io::Cursor::new(Vec::new());
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&img).unwrap();
            out.into_inner()
        };
        let tracks = tracks_of(&d);
        assert!(replace(&crate::turn::Turn::for_tests(), &tracks, Some((&new, "image/jpeg"))).is_empty());
        for t in [&one, &two] {
            assert_eq!(cratarr_media::serve::art::embedded(t).unwrap().1, new, "one front cover inside: the new one");
        }
        assert_eq!(audio_of(&std::fs::read(&one).unwrap(), Kind::Flac).unwrap(), audio.as_slice(), "the audio as it was");
        assert!(replace(&crate::turn::Turn::for_tests(), &tracks, Some((&old, "image/jpeg"))).is_empty());
        assert_eq!(cratarr_media::serve::art::embedded(&one).unwrap().1, old);
        write_file(&crate::turn::Turn::for_tests(), &d.join("cover.jpg"), &new).unwrap();
        assert_eq!(std::fs::read(d.join("cover.jpg")).unwrap(), new);
        std::fs::remove_dir_all(&d).ok();
    }

    /// The pictures a FLAC holds, each as it lies.
    fn pictures_of(track: &Path) -> Vec<(lofty::picture::PictureType, Vec<u8>)> {
        use lofty::prelude::*;
        lofty::read_from_path(track).unwrap().tags().iter().flat_map(|t| t.pictures()).map(|p| (p.pic_type(), p.data().to_vec())).collect()
    }

    /// A FLAC's pictures lie on the file, not in its comments: a new one takes the old one's place, and none takes it out.
    #[test]
    fn a_flacs_front_cover_is_replaced_and_taken_out_and_nothing_else_goes_with_it() {
        use lofty::picture::{MimeType, Picture, PictureType};
        let d = dir("flac-pictures");
        let one = flac(&d, "01");
        let (old, new) = (jpeg(&d.join("old.jpg")), b"a new picture".to_vec());
        let back = Picture::unchecked(b"the back".to_vec()).pic_type(PictureType::CoverBack).mime_type(MimeType::Jpeg).build();
        crate::retag::rewrite(&crate::turn::Turn::for_tests(), &one, |t| t.push_picture(back), |_| Ok(())).unwrap();
        let tracks = [one.clone()];
        let audio = audio_of(&std::fs::read(&one).unwrap(), Kind::Flac).unwrap().to_vec();

        assert!(replace(&crate::turn::Turn::for_tests(), &tracks, Some((&old, "image/jpeg"))).is_empty());
        assert!(replace(&crate::turn::Turn::for_tests(), &tracks, Some((&new, "image/jpeg"))).is_empty());
        let mut held = pictures_of(&one);
        held.sort_by_key(|(_, b)| b.len());
        assert_eq!(held, [(PictureType::CoverBack, b"the back".to_vec()), (PictureType::CoverFront, new.clone())], "one front cover, the new one");
        assert_eq!(cratarr_media::serve::art::embedded(&one).unwrap().1, new);

        assert!(replace(&crate::turn::Turn::for_tests(), &tracks, None).is_empty());
        assert_eq!(pictures_of(&one), [(PictureType::CoverBack, b"the back".to_vec())], "only the front cover goes");
        assert_eq!(audio_of(&std::fs::read(&one).unwrap(), Kind::Flac).unwrap(), audio.as_slice(), "the audio as it was");
        std::fs::remove_dir_all(&d).ok();
    }

    /// A tag written beside a picture leaves the picture as it was.
    #[test]
    fn a_tag_written_into_a_flac_leaves_its_picture() {
        let d = dir("flac-keeps");
        let one = flac(&d, "01");
        let picture = jpeg(&d.join("cover.jpg"));
        complete(&crate::turn::Turn::for_tests(), &d).unwrap();
        crate::retag::set_bpm(&crate::turn::Turn::for_tests(), &one, Some(90)).unwrap();
        assert_eq!(pictures_of(&one).into_iter().map(|p| p.1).collect::<Vec<_>>(), [picture]);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn a_folder_without_a_cover_file_gets_one_from_the_picture_inside_its_tracks() {
        let d = dir("file");
        let one = flac(&d, "01");
        let cover = jpeg(&d.join("cover.jpg"));
        complete(&crate::turn::Turn::for_tests(), &d).unwrap();
        std::fs::remove_file(d.join("cover.jpg")).unwrap();
        let two = flac(&d, "02");
        let done = complete(&crate::turn::Turn::for_tests(), &d).unwrap();
        assert_eq!(done.cover_file.as_deref(), Some(d.join("cover.jpg").as_path()));
        assert_eq!(std::fs::read(d.join("cover.jpg")).unwrap(), cover);
        assert_eq!(done.embedded, vec![two], "the track without one got it too");
        assert!(cratarr_media::serve::art::embedded(&one).is_some());
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn without_a_cover_anywhere_nothing_changes_and_other_formats_are_left_as_they_are() {
        let d = dir("none");
        let one = flac(&d, "01");
        let before = std::fs::read(&one).unwrap();
        let done = complete(&crate::turn::Turn::for_tests(), &d).unwrap();
        assert!(done.cover_file.is_none() && done.embedded.is_empty() && done.left.is_empty());
        assert_eq!(std::fs::read(&one).unwrap(), before);
        jpeg(&d.join("cover.jpg"));
        std::fs::write(d.join("03.ogg"), b"OggS not really").unwrap();
        let done = complete(&crate::turn::Turn::for_tests(), &d).unwrap();
        assert_eq!(done.embedded, vec![one]);
        assert_eq!(done.left.len(), 1);
        assert!(done.left[0].1.contains("only FLAC and MP3"));
        std::fs::remove_dir_all(&d).ok();
    }
}
