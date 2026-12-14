//! SCENARIOS-AN1 AN1.8: the library's reads of the music volume within limits. Its tag reads keep the one pace of background reads,
//! each batch an item at the gate, its bytes counted at the reader; and a read that only needs tags reads only the tags' bytes, never
//! the cover each file carries. The tests write their own files.

use std::sync::Arc;

use cratarr_domain::pace::Pace;

use super::*;
use cratarr_catalogue::tags;
use cratarr_core::run::pace::Gate;

/// A folder of the test's own.
fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cratarr-an1-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A 2 MB cover, as every file of the library carries one.
fn cover() -> lofty::picture::Picture {
    use lofty::picture::{MimeType, Picture, PictureType};
    Picture::unchecked(vec![0xAB; 2_000_000]).pic_type(PictureType::CoverFront).mime_type(MimeType::Jpeg).build()
}

/// A FLAC and an MP3 in `d`, each its artist tagged and its 2 MB cover inside.
fn covered(d: &Path) -> [PathBuf; 2] {
    use lofty::config::{ParseOptions, WriteOptions};
    use lofty::file::AudioFile;
    use lofty::ogg::OggPictureStorage;
    use lofty::tag::Accessor;
    let f = tags::fixtures::flac(d, "covered");
    let mut file = lofty::flac::FlacFile::read_from(&mut std::fs::File::open(&f).unwrap(), ParseOptions::new()).unwrap();
    let mut vc = file.remove_vorbis_comments().unwrap_or_default();
    vc.push("ARTIST".into(), "Ott".into());
    vc.insert_picture(cover(), None).unwrap();
    file.set_vorbis_comments(vc);
    file.save_to_path(&f, WriteOptions::default()).unwrap();
    let m = d.join("covered.mp3");
    tags::fixtures::mp3(&m);
    let mut file = lofty::mpeg::MpegFile::read_from(&mut std::fs::File::open(&m).unwrap(), ParseOptions::new()).unwrap();
    let mut tag = file.remove_id3v2().unwrap_or_default();
    tag.set_artist("Ott".into());
    tag.insert_picture(cover());
    file.set_id3v2(tag);
    file.save_to_path(&m, WriteOptions::default()).unwrap();
    [f, m]
}

/// AN1.8 (red first): a read that only needs tags (the library's) reads only the tags' bytes: a FLAC and an MP3 each carrying a 2 MB
/// cover inside are read for their tags in a few KB, counted at the reader, never their picture; their tags as before.
#[test]
fn a_tag_read_reads_only_the_tags_bytes() {
    let d = dir("tag-bytes");
    for t in covered(&d) {
        let size = std::fs::metadata(&t).unwrap().len();
        assert!(size > 2_000_000, "{}: its cover inside", t.display());
        let (read, bytes) = cratarr_media::analysis::reads::counted(|| tags::read(&t));
        let (got, issue) = read.unwrap();
        assert_eq!(issue, None, "{}", t.display());
        assert!(got.items.iter().any(|(_, n, v)| *n == Some("artist") && v == "Ott"), "{}: its tags read as before", t.display());
        assert!(got.duration_ms.is_some(), "{}: its length read as before", t.display());
        assert!(bytes > 0, "{}: counted at the reader", t.display());
        assert!(bytes < 200_000, "{}: {bytes} bytes read of its {size}: the tags', never the cover's", t.display());
    }
    std::fs::remove_dir_all(&d).ok();
}

/// AN1.8 (red first): the library's tag reads keep the one pace. Six files read two at a time: each batch an item at the gate, its
/// bytes counted at the reader, and the next batch starts no sooner than its bytes at the budget (here 2 KB/s) or the gap after it: the
/// reads never pass the budget a second, plus one batch.
#[tokio::test(start_paused = true)]
async fn the_library_reads_its_tags_at_the_pace() {
    let d = dir("tag-pace");
    for n in 1..=6 {
        tags::fixtures::flac(&d, &format!("{n:02}"));
    }
    let cat = Arc::new(Catalogue::open(None, vec![d.clone()]).unwrap());
    cat.walk_all();
    let pace = Pace { budget: 2_000, ..cratarr_domain::pace::BACKGROUND };
    let gate = Gate::leaked(pace);
    let read = read_tags_paced(&cat, gate, 2).await.unwrap();
    assert_eq!(read, 6, "every file's tags read");
    let (starts, bytes) = (gate.starts(), gate.bytes());
    assert_eq!(starts.len(), 3, "a batch an item at the gate: {starts:?}");
    assert!(bytes.iter().take(3).all(|b| *b > 0), "each batch's bytes counted at the reader: {bytes:?}");
    for k in 1..starts.len() {
        let after = (bytes[k - 1] * 1_000 / pace.budget).max(pace.gap_ms);
        assert!(starts[k] - starts[k - 1] >= after, "batch {k} started {} after the last, its bytes ({}) at the budget ask {after}", starts[k] - starts[k - 1], bytes[k - 1]);
    }
    std::fs::remove_dir_all(&d).ok();
}
