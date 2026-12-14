use cratarr_domain::ids::FolderKey;
use std::path::PathBuf;
use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use super::super::{Catalogue, PRESENT, PRESENT_F, READ, identity};

/// A file's beats and downbeats by Beat this! (decision 0049, amended), as heard: milliseconds from the start.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BeatThisRow {
    pub folder: FolderKey,
    pub rel: String,
    pub size: u64,
    pub mtime: i64,
    pub beats: Vec<u32>,
    pub downbeats: Vec<u32>,
}

/// A track's AudioMuse analysis as kept (decision 0054): AudioMuse's own words for it (`app::audiomuse` reads them).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AudioMuseRow {
    pub track: i64,
    pub energy: Option<f64>,
    /// "D minor".
    pub key: Option<String>,
    /// AudioMuse's style tags with their scores, as it writes them.
    pub style: Option<String>,
    /// CLAP's moods with their scores, as AudioMuse writes them.
    pub moods: Option<String>,
    /// The similarity vector: little-endian 32-bit floats.
    pub embedding: Option<Vec<u8>>,
}

fn audiomuse_row(r: &rusqlite::Row) -> rusqlite::Result<AudioMuseRow> {
    Ok(AudioMuseRow { track: r.get(0)?, energy: r.get(1)?, key: r.get(2)?, style: r.get(3)?, moods: r.get(4)?, embedding: r.get(5)? })
}

// The analysis' columns as `analysis_row` reads them (the struct's order).
/// The shape's columns come from `analysis_shape s`, joined by every query that names these.
pub(super) const ANALYSIS_COLS: &str =
    "a.version, a.duration_secs, a.loudness_lufs, a.track_gain_db, a.track_peak, s.blocks, a.bpm, a.bpm_confidence, s.waveform, a.complete, a.four";
/// The join `ANALYSIS_COLS` needs, after `analysis a`.
pub(super) const SHAPE_JOIN: &str = "LEFT JOIN analysis_shape s ON s.folder = a.folder AND s.rel = a.rel";

/// 0.17's step's part `band_wave` done (M1, `Catalogue::band_waves_apart`), its report the waves apart.
pub(crate) const BAND_WAVE_MARK: &str = "017:band_wave";
/// The part `band_wave` says how many waves are apart once past each this many (W1): a few lines on production's 5,000.
const BAND_WAVES_SAID: u64 = 5_000;
/// The one read of the shape where the part `band_wave` was marked by hand (P6, `Catalogue::copy_kept_band_wave`): one row by its
/// key, the file being worked on.
pub(crate) const KEPT_BAND_WAVE: &str = "SELECT band_wave FROM analysis_shape WHERE folder = ?1 AND rel = ?2";

/// The analysis pass's question (M1): present files with an analysis as they are now and no waveform in three bands of this
/// form (`?2`) nor the mark of one that failed (`?3`), newest music first. `analysis_band_wave` is read through its index of
/// forms (`INDEXED BY`, whatever the planner would guess), so no wave is read, and `analysis_shape`, whose rows hold the
/// visuals' signals behind which 0.16.2 kept the wave, not at all.
pub(crate) fn without_band_wave_sql() -> String {
    format!(
        "SELECT f.folder, f.rel, f.size, f.mtime FROM files f
           JOIN analysis a ON a.folder = f.folder AND a.rel = f.rel AND a.size = f.size AND a.mtime = f.mtime
           LEFT JOIN analysis_band_wave w INDEXED BY analysis_band_wave_form ON w.folder = a.folder AND w.rel = a.rel
           LEFT JOIN tracks t ON t.id = f.track
         WHERE {PRESENT_F} AND f.state = ?1 AND (a.complete IS NULL OR a.complete != 0)
           AND (w.form IS NULL OR w.form NOT IN (?2, ?3))
         ORDER BY t.born DESC, f.mtime DESC LIMIT ?4"
    )
}

fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// The time signature of Beat this!'s beats and downbeats (milliseconds): beats a bar (0: none sure) and how sure.
pub(super) fn meter_of(beats: &[u32], downbeats: &[u32]) -> (i64, f64) {
    let secs = |v: &[u32]| v.iter().map(|m| f64::from(*m) / 1000.0).collect::<Vec<f64>>();
    cratarr_media::analysis::rhythm::meter(&secs(beats), &secs(downbeats)).map_or((0, 0.0), |(n, sure)| (i64::from(n), f64::from(sure)))
}

fn store_analysis(db: &Connection, folder: FolderKey, rel: &str, size: u64, mtime: i64, a: &cratarr_media::analysis::Analysis, now: i64) -> Result<()> {
    db.prepare_cached(
        "INSERT OR REPLACE INTO analysis (folder, rel, size, mtime, version, duration_secs, loudness_lufs, track_gain_db,
           track_peak, bpm, bpm_confidence, waveform, blocks, analysed_at, complete, four)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, NULL, NULL, ?12, ?13, ?14)",
    )?
    .execute(params![
        folder.number(),
        rel,
        size as i64,
        mtime,
        a.version,
        a.duration_secs,
        a.loudness_lufs,
        a.track_gain_db,
        a.track_peak,
        a.bpm,
        a.bpm_confidence,
        now,
        a.complete,
        a.rhythm.map(|r| r.four)
    ])?;
    db.prepare_cached("INSERT OR REPLACE INTO analysis_shape (folder, rel, waveform, blocks, beats) VALUES (?1, ?2, ?3, ?4, ?5)")?
        .execute(params![folder.number(), rel, a.waveform, blocks_bytes(&a.blocks), a.beats.as_ref().map(|b| b.0.as_slice())])?;
    // The old analysis' waveform in three bands goes with it, as what the shape's row held goes as it is replaced (M1).
    db.prepare_cached("DELETE FROM analysis_band_wave WHERE folder = ?1 AND rel = ?2")?.execute(params![folder.number(), rel])?;
    Ok(())
}

fn analysis_row(r: &rusqlite::Row) -> rusqlite::Result<cratarr_media::analysis::Analysis> {
    analysis_row_at(r, 0)
}

/// The first byte of the stored gating blocks: their format (1: six bytes a bin follow).
pub(crate) const BLOCKS_FORMAT: u8 = 1;

/// The gating blocks as stored: a format byte, then six bytes a bin (its index, then its count, little-endian).
pub(crate) fn blocks_bytes(blocks: &cratarr_media::analysis::Loudness) -> Vec<u8> {
    let mut out = Vec::with_capacity(1 + blocks.0.len() * 6);
    out.push(BLOCKS_FORMAT);
    for (bin, count) in &blocks.0 {
        out.extend_from_slice(&bin.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
    }
    out
}

/// The gating blocks from their stored form: bytes, or (kept before the shape moved apart) JSON text.
pub(crate) fn blocks_from(value: rusqlite::types::ValueRef) -> cratarr_media::analysis::Loudness {
    use rusqlite::types::ValueRef;
    match value {
        ValueRef::Blob([BLOCKS_FORMAT, b @ ..]) => cratarr_media::analysis::Loudness(
            b.chunks_exact(6)
                .map(|c| (u16::from_le_bytes([c[0], c[1]]), u32::from_le_bytes([c[2], c[3], c[4], c[5]])))
                .collect(),
        ),
        ValueRef::Text(t) => std::str::from_utf8(t).ok().and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default(),
        _ => Default::default(),
    }
}

/// An analysis from `ANALYSIS_COLS` starting at column `at`.
pub(super) fn analysis_row_at(r: &rusqlite::Row, at: usize) -> rusqlite::Result<cratarr_media::analysis::Analysis> {
    let blocks = blocks_from(r.get_ref(at + 5)?);
    Ok(cratarr_media::analysis::Analysis {
        version: r.get(at)?,
        duration_secs: r.get::<_, Option<f64>>(at + 1)?.unwrap_or(0.0),
        loudness_lufs: r.get::<_, Option<f64>>(at + 2)?.unwrap_or(0.0) as f32,
        track_gain_db: r.get::<_, Option<f64>>(at + 3)?.unwrap_or(0.0) as f32,
        track_peak: r.get::<_, Option<f64>>(at + 4)?.unwrap_or(0.0) as f32,
        blocks,
        bpm: r.get::<_, Option<f64>>(at + 6)?.map(|b| b as f32),
        bpm_confidence: r.get::<_, Option<f64>>(at + 7)?.unwrap_or(0.0) as f32,
        waveform: r.get::<_, Option<Vec<u8>>>(at + 8)?.unwrap_or_default(),
        complete: r.get(at + 9)?,
        rhythm: r.get::<_, Option<f64>>(at + 10)?.map(|f| cratarr_media::analysis::rhythm::Rhythm { four: f as f32 }),
        // Read apart (`Catalogue::beats_of`): a few kilobytes no list needs.
        beats: None,
    })
}

/// The rows of `analysis_shape` the part `band_wave` reads at a time (M1): a batch a transaction.
pub const BAND_WAVE_BATCH: usize = 500;

/// The part `band_wave` (M1): the waveforms in three bands apart from the visuals' signals, once. Blocking.
pub fn band_waves(cat: &Catalogue) -> Result<()> {
    let started = std::time::Instant::now();
    if let Some(apart) = cat.band_waves_apart(BAND_WAVE_BATCH, &|| Ok(())).context("0.17's step, part band_wave")? {
        tracing::info!(target: "library", band_waves = apart, secs = started.elapsed().as_secs(), "0.17's step: the waveforms in three bands apart from the visuals' signals");
    }
    Ok(())
}

impl Catalogue {

    /// Keeps a file's analysis (the pass, or an import): replaces what it had. Blocking.
    pub fn store_analysis(&self, folder: FolderKey, rel: &str, size: u64, mtime: i64, a: &cratarr_media::analysis::Analysis) -> Result<()> {
        // SE1: the analysis, its shape and its bands' going, in one transaction.
        self.store.owned::<cratarr_media::Mark>().write_blocking(|tx| store_analysis(tx, folder, rel, size, mtime, a, now_secs()))
    }

    /// AudioMuse's analysis (decision 0054), all of it replaced by `rows`: what the PC's export holds now. Blocking.
    pub fn replace_audiomuse(&self, rows: &[AudioMuseRow]) -> Result<()> {
        self.store.owned::<cratarr_media::Mark>().write_blocking(|tx| {
            tx.execute("DELETE FROM audiomuse", [])?;
            {
                let mut st = tx.prepare("INSERT OR REPLACE INTO audiomuse (track, energy, key, style, moods, embedding) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?;
                for r in rows {
                    st.execute(params![r.track, r.energy, r.key, r.style, r.moods, r.embedding])?;
                }
            }
            Ok(())
        })
    }

    /// A track's AudioMuse analysis, where it has one. Blocking.
    pub fn audiomuse_of(&self, track: cratarr_domain::ids::TrackId) -> Option<AudioMuseRow> {
        let track = track.number();
        self.store.read_or_default("audiomuse_of", |db| db
            .query_row("SELECT track, energy, key, style, moods, embedding FROM audiomuse WHERE track = ?1", [track], audiomuse_row)
            .optional()
            .ok()
            .flatten())
    }

    /// Several at once, in one transaction (an import's batch). Blocking.
    ///
    /// A file already analysed as it is (the same size and mtime, this version or newer) keeps its analysis and only
    /// takes what it lacks (0.15: rhythm, the library measured again on the PC): its beats may be Beat this!'s and its
    /// shapes worked out since, which a whole new row would throw away. Returns how many only took what they lacked.
    pub fn store_analyses(&self, items: &[(i64, String, u64, i64, cratarr_media::analysis::Analysis)]) -> Result<usize> {
        self.store.owned::<cratarr_media::Mark>().write_blocking(|tx| {
            let now = now_secs();
            let mut filled = 0;
            for (folder, rel, size, mtime, a) in items {
                let kept = tx
                    .prepare_cached("SELECT 1 FROM analysis WHERE folder = ?1 AND rel = ?2 AND size = ?3 AND mtime = ?4 AND version >= ?5")?
                    .exists(params![folder, rel, *size as i64, mtime, a.version])?;
                if kept {
                    tx.prepare_cached("UPDATE analysis SET four = coalesce(?3, four) WHERE folder = ?1 AND rel = ?2")?
                        .execute(params![folder, rel, a.rhythm.map(|r| r.four)])?;
                    filled += 1;
                } else {
                    store_analysis(tx, FolderKey::of_row(*folder), rel, *size, *mtime, a, now)?;
                }
            }
            Ok(filled)
        })
    }

    /// A file's analysis, while the file is as it was then (same size and mtime); any version. Blocking.
    pub fn analysis_of(&self, folder: FolderKey, rel: &str) -> Option<cratarr_media::analysis::Analysis> {
        self.store.read_or_default("analysis_of", |db| {
            db.query_row(
                &format!(
                    "SELECT {ANALYSIS_COLS} FROM analysis a JOIN files f ON f.folder = a.folder AND f.rel = a.rel {SHAPE_JOIN}
                     WHERE a.folder = ?1 AND a.rel = ?2 AND a.size = f.size AND a.mtime = f.mtime"
                ),
                params![folder.number(), rel],
                analysis_row,
            )
            .optional()
            .ok()
            .flatten()
        })
    }

    /// When a file's analysis was made, and its version (the waveform's ETag), while the file is as it was then.
    pub fn analysis_stamp(&self, folder: FolderKey, rel: &str) -> Option<(i64, u32)> {
        self.store.read_or_default("analysis_stamp", |db| db
            .query_row(
                "SELECT a.analysed_at, a.version FROM analysis a JOIN files f ON f.folder = a.folder AND f.rel = a.rel
                 WHERE a.folder = ?1 AND a.rel = ?2 AND a.size = f.size AND a.mtime = f.mtime",
                params![folder.number(), rel],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .ok()
            .flatten())
    }

    /// A file's beats (decision 0046), while it is as it was analysed: `None` without such an analysis, `Some(None)`
    /// when that analysis has none worked out yet (it is from before they were kept). Blocking.
    pub fn beats_of(&self, folder: FolderKey, rel: &str) -> Option<Option<cratarr_media::analysis::Beats>> {
        self.shape_blob(folder, rel, "beats").map(|b| b.map(cratarr_media::analysis::Beats))
    }

    /// Keeps a file's beats beside its analysis, which stays as it is, when that analysis is of the file as it was
    /// (`size`, `mtime`) when the beats were worked out; an analysis without a shape row gets one holding only them.
    /// Whether they were kept. Blocking.
    /// `by_beat_this`: they are Beat this!'s (decision 0049, amended), not the analysis' own grid.
    pub fn store_beats(&self, folder: FolderKey, rel: &str, size: u64, mtime: i64, beats: &cratarr_media::analysis::Beats, by_beat_this: bool) -> Result<bool> {
        let kept = self.store_shape_blob(folder, rel, size, mtime, "beats", &beats.0)?;
        if kept {
            self.store.owned::<cratarr_media::Mark>().write_blocking(|tx| Ok(tx.execute(
                "UPDATE analysis_shape SET beats_by = ?3 WHERE folder = ?1 AND rel = ?2",
                params![folder.number(), rel, by_beat_this.then_some(1)],
            )?))?;
        }
        Ok(kept)
    }

    /// Whether a file's kept beats are Beat this!'s (decision 0049, amended). Blocking.
    pub fn beats_are_beat_this(&self, folder: FolderKey, rel: &str) -> bool {
        self.store.read_or_default("beats_are_beat_this", |db| db
            .query_row("SELECT beats_by FROM analysis_shape WHERE folder = ?1 AND rel = ?2", params![folder.number(), rel], |r| r.get::<_, Option<i64>>(0))
            .optional()
            .ok()
            .flatten()
            .flatten()
            == Some(1))
    }

    /// Beat this!'s beats and downbeats (decision 0049, amended), in one transaction: each replaces what its file had.
    /// Blocking.
    pub fn store_beat_this(&self, rows: &[BeatThisRow]) -> Result<()> {
        let millis = |v: &[u32]| v.iter().flat_map(|m| m.to_le_bytes()).collect::<Vec<u8>>();
        self.store.owned::<cratarr_media::Mark>().write_blocking(|tx| {
            let now = now_secs();
            {
                let mut st = tx.prepare(
                    "INSERT OR REPLACE INTO beat_this (folder, rel, size, mtime, beats, downbeats, at, meter, meter_sure)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                )?;
                for r in rows {
                    let (meter, sure) = meter_of(&r.beats, &r.downbeats);
                    st.execute(params![r.folder.number(), r.rel, r.size as i64, r.mtime, millis(&r.beats), millis(&r.downbeats), now, meter, sure])?;
                }
            }
            Ok(())
        })
    }

    /// A file's beats and downbeats by Beat this! (seconds), while the file is as it was heard. Blocking.
    pub fn beat_this_of(&self, folder: FolderKey, rel: &str) -> Option<(Vec<f64>, Vec<f64>)> {
        let seconds = |b: Vec<u8>| b.chunks_exact(4).map(|c| f64::from(u32::from_le_bytes([c[0], c[1], c[2], c[3]])) / 1000.0).collect::<Vec<f64>>();
        self.store.read_or_default("beat_this_of", |db| db
            .query_row(
                &format!(
                    "SELECT b.beats, b.downbeats FROM beat_this b JOIN files f ON f.folder = b.folder AND f.rel = b.rel
                     WHERE b.folder = ?1 AND b.rel = ?2 AND b.size = f.size AND b.mtime = f.mtime AND {PRESENT_F}"
                ),
                params![folder.number(), rel],
                |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, Vec<u8>>(1)?)),
            )
            .optional()
            .ok()
            .flatten()
            .map(|(b, d)| (seconds(b), seconds(d))))
    }

    /// Present audio files without Beat this!'s beats for them as they are, newest first (by when the track was first
    /// seen), at most `limit`: all of them (`since` none: the PC's list), or those first seen or changed since `since`
    /// (seconds; the NAS's own, new music). (folder, rel, path, size, mtime). Blocking.
    pub fn without_beat_this(&self, since: Option<i64>, limit: usize) -> Result<Vec<(i64, String, PathBuf, u64, i64)>> {
        let folders = self.folders();
        let db = self.reader()?;
        let mut st = db.prepare(&format!(
            "SELECT f.folder, f.rel, f.size, f.mtime FROM files f
               LEFT JOIN beat_this b ON b.folder = f.folder AND b.rel = f.rel AND b.size = f.size AND b.mtime = f.mtime
               LEFT JOIN analysis_failed x ON x.folder = f.folder AND x.rel = f.rel AND x.work = 'beat_this' AND x.size = f.size AND x.mtime = f.mtime
               LEFT JOIN tracks t ON t.id = f.track
             WHERE {PRESENT_F} AND f.state = ?1 AND b.rel IS NULL AND x.rel IS NULL AND (?2 IS NULL OR t.born >= ?2 OR f.mtime >= ?2)
             ORDER BY t.born DESC, f.mtime DESC, f.rel LIMIT ?3"
        ))?;
        let rows = st.query_map(params![READ, since, i64::try_from(limit).unwrap_or(i64::MAX)], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?.max(0) as u64, r.get::<_, i64>(3)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (folder, rel, size, mtime) = row?;
            if let Some(root) = folders.get(FolderKey::of_row(folder)) {
                let path = root.join(&rel);
                out.push((folder, rel, path, size, mtime));
            }
        }
        Ok(out)
    }

    /// A file's signals (decision 0046, amended), as `beats_of`: `Some(None)` until the visuals first asked.
    pub fn signals_of(&self, folder: FolderKey, rel: &str) -> Option<Option<cratarr_media::analysis::signals::Signals>> {
        // The file as it is now, as analysed (as `shape_blob` judges), then its signals in their own file (SCENARIOS-AN2 AN2.5).
        let (size, mtime): (i64, i64) = self.store.read_or_default("signals_of", |c| c
            .query_row(
                "SELECT f.size, f.mtime FROM analysis a JOIN files f ON f.folder = a.folder AND f.rel = a.rel
                 WHERE a.folder = ?1 AND a.rel = ?2 AND a.size = f.size AND a.mtime = f.mtime",
                params![folder.number(), rel],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .ok()
            .flatten())?;
        Some(self.signals.get(folder, rel, size, mtime).map(cratarr_media::analysis::signals::Signals))
    }

    /// Keeps a file's signals beside its analysis, as `store_beats` keeps beats (and leaves them as they are).
    pub fn store_signals(&self, folder: FolderKey, rel: &str, size: u64, mtime: i64, signals: &cratarr_media::analysis::signals::Signals) -> Result<bool> {
        // Only for a file analysed as it is now (as `store_shape_blob` keeps the shape), in the signals' own file (AN2.5).
        let as_now = self.store.read_blocking("store_signals", |c| Ok(c
            .query_row("SELECT 1 FROM analysis WHERE folder = ?1 AND rel = ?2 AND size = ?3 AND mtime = ?4", params![folder.number(), rel, size as i64, mtime], |_| Ok(()))
            .optional()?
            .is_some()))?;
        if !as_now {
            return Ok(false);
        }
        self.signals.put(folder, rel, size as i64, mtime, &signals.0)
    }

    /// AN2.5's sweep: the signals kept for a file the catalogue has no row of, present or gone, dropped. Each library build's.
    pub fn sweep_signals(&self) -> usize {
        if !self.signals.opened() {
            return 0;
        }
        self.store.read_or_default("sweep_signals", |db| {
            let Ok(mut st) = db.prepare_cached("SELECT 1 FROM files WHERE folder = ?1 AND rel = ?2") else { return 0 };
            self.signals.sweep(&mut |folder, rel| !st.exists(params![folder, rel]).unwrap_or(true))
        })
    }

    /// A file's waveform in three bands, as `signals_of`: `Some(None)` until it is first worked out. Apart from the shape (M1).
    pub fn band_wave_of(&self, folder: FolderKey, rel: &str) -> Option<Option<cratarr_media::analysis::band_wave::BandWave>> {
        self.store.read_or_default("band_wave_of", |db| db
            .query_row(
                "SELECT w.band_wave FROM analysis a JOIN files f ON f.folder = a.folder AND f.rel = a.rel
                   LEFT JOIN analysis_band_wave w ON w.folder = a.folder AND w.rel = a.rel
                 WHERE a.folder = ?1 AND a.rel = ?2 AND a.size = f.size AND a.mtime = f.mtime",
                params![folder.number(), rel],
                |r| r.get::<_, Option<Vec<u8>>>(0),
            )
            .optional()
            .ok()
            .flatten()
            .map(|w| w.map(cratarr_media::analysis::band_wave::BandWave)))
    }

    /// Keeps a file's waveform in three bands, or the mark of one that failed, apart from the shape with its form (M1), where
    /// the file has an analysis as it is now (`size`, `mtime`): false where it has none.
    pub fn store_band_wave(&self, folder: FolderKey, rel: &str, size: u64, mtime: i64, wave: &cratarr_media::analysis::band_wave::BandWave) -> Result<bool> {
        let n = self.store.owned::<cratarr_media::Mark>().write_blocking(|tx| Ok(tx.execute(
            "INSERT INTO analysis_band_wave (folder, rel, form, band_wave)
               SELECT ?1, ?2, ?5, ?6 WHERE EXISTS (SELECT 1 FROM analysis a WHERE a.folder = ?1 AND a.rel = ?2 AND a.size = ?3 AND a.mtime = ?4)
             ON CONFLICT (folder, rel) DO UPDATE SET form = excluded.form, band_wave = excluded.band_wave",
            params![folder.number(), rel, size as i64, mtime, wave.form(), wave.0],
        )?))?;
        Ok(n > 0)
    }

    /// A file's spectrum (`analysis::spectrum`): None without an analysis as the file is now; Some(None) not worked
    /// out yet.
    pub fn spectrum_of(&self, folder: FolderKey, rel: &str) -> Option<Option<cratarr_media::analysis::spectrum::Spectrum>> {
        self.shape_blob(folder, rel, "spectrum").map(|b| b.map(cratarr_media::analysis::spectrum::Spectrum))
    }

    /// Keeps a file's spectrum beside its analysis (false: the file has no analysis as it is now); or the mark of one
    /// that could not be worked out (`spectrum::FAILED`).
    pub fn store_spectrum(&self, folder: FolderKey, rel: &str, size: u64, mtime: i64, spectrum: &cratarr_media::analysis::spectrum::Spectrum) -> Result<bool> {
        self.store_shape_blob(folder, rel, size, mtime, "spectrum", &spectrum.0)
    }

    /// Marks a file its waveform in three bands could not be worked out of (`band_wave::FAILED`), as it is now.
    pub fn store_band_wave_failed(&self, folder: FolderKey, rel: &str, size: u64, mtime: i64) -> Result<bool> {
        self.store_band_wave(folder, rel, size, mtime, &cratarr_media::analysis::band_wave::BandWave(vec![cratarr_media::analysis::band_wave::FAILED]))
    }

    /// P6 (W6): the waveform in three bands 0.16 kept in a file's shape row, copied apart where the file has none apart, is as it
    /// was analysed and as the pass took it (`size`, `mtime`), and that wave is of the current form or the mark of one that
    /// failed: what the part `band_wave` would have copied, had its mark not been set by hand (the runbook's escape). So the pass
    /// copies a kept wave and decodes none. One shape row read by its key (`KEPT_BAND_WAVE`: the signals behind it the one file's
    /// alone), never written. False: none to copy. Blocking.
    pub fn copy_kept_band_wave(&self, folder: FolderKey, rel: &str, size: u64, mtime: i64) -> Result<bool> {
        use cratarr_media::analysis::band_wave::BandWave;
        if self.file_to_analyse(folder, rel).is_none_or(|(_, s, m)| (s, m) != (size, mtime)) {
            return Ok(false);
        }
        // SE1: changed, in one transaction.
        self.store.owned::<cratarr_media::Mark>().write_blocking(|tx| {
            if tx.query_row("SELECT 1 FROM analysis_band_wave WHERE folder = ?1 AND rel = ?2", params![folder.number(), rel], |_| Ok(())).optional()?.is_some() {
                return Ok(false);
            }
            let kept: Option<Vec<u8>> = tx.query_row(KEPT_BAND_WAVE, params![folder.number(), rel], |r| r.get(0)).optional()?.flatten();
            // An older form is worked out again, as the pass's question asks it to be.
            let Some(wave) = kept.map(BandWave).filter(|w| w.form() != 0) else { return Ok(false) };
            let n = tx.execute(
                "INSERT INTO analysis_band_wave (folder, rel, form, band_wave)
                   SELECT ?1, ?2, ?5, ?6 WHERE EXISTS (SELECT 1 FROM analysis a WHERE a.folder = ?1 AND a.rel = ?2 AND a.size = ?3 AND a.mtime = ?4)
                 ON CONFLICT (folder, rel) DO NOTHING",
                params![folder.number(), rel, size as i64, mtime, wave.form(), wave.0],
            )?;
            Ok(n > 0)
        })
    }

    /// Present files with an analysis as they are now but no waveform in three bands (or one of an older form), and not
    /// marked as failed: the analysis pass's work when it has nothing else to do, newest music first. Asked through the
    /// index of forms alone (M1, `without_band_wave_sql`). Blocking.
    pub fn without_band_wave(&self, limit: usize) -> Result<Vec<(i64, String, PathBuf, u64, i64)>> {
        use cratarr_media::{analysis::band_wave::FAILED, analysis::band_wave::FORMAT};
        let folders = self.folders();
        let db = self.reader()?;
        let mut st = db.prepare(&without_band_wave_sql())?;
        let rows = st.query_map(params![READ, FORMAT, FAILED, limit as i64], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?.max(0) as u64, r.get::<_, i64>(3)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (folder, rel, size, mtime) = row?;
            let Some(root) = folders.get(FolderKey::of_row(folder)) else { continue };
            out.push((folder, rel.clone(), root.join(&rel), size, mtime));
        }
        Ok(out)
    }

    /// Another live record of a record's names (folded as the had rule folds them, `identity::fold`) with a present file in one of
    /// `folders`: another edition of it there (OQ1, the owner: two records by their tracks, said by name, with no action). Its
    /// folder, the lowest. Blocking.
    pub fn other_edition_in(&self, record: i64, folders: &[FolderKey]) -> Result<Option<i64>> {
        // SE2: the records' tables read here, made as the records.
        let _records = cratarr_core::db::owned::acting::<cratarr_discography::Mark>();
        if folders.is_empty() {
            return Ok(None);
        }
        let db = self.reader()?;
        let named: Option<(String, String)> =
            db.query_row("SELECT COALESCE(artist, ''), COALESCE(title, '') FROM records WHERE id = ?1", [record], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        let Some((artist, title)) = named.map(|(a, t)| (identity::fold(&a), identity::fold(&t))).filter(|(a, t)| !a.is_empty() && !t.is_empty()) else {
            return Ok(None);
        };
        let within = folders.iter().map(|f| f.number().to_string()).collect::<Vec<_>>().join(", ");
        let mut st = db.prepare(&format!(
            "SELECT COALESCE(r.artist, ''), COALESCE(r.title, ''), min(f.folder) FROM records r JOIN tracks t ON t.record = r.id JOIN files f ON f.track = t.id
             WHERE r.id != ?1 AND r.merged_into IS NULL AND {PRESENT_F} AND f.folder IN ({within}) GROUP BY r.id ORDER BY 3"
        ))?;
        let rows = st.query_map([record], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?;
        for row in rows {
            let (a, t, folder) = row?;
            if identity::fold(&a) == artist && identity::fold(&t) == title {
                return Ok(Some(folder));
            }
        }
        Ok(None)
    }

    /// 0.17's step's part `band_wave` (M1): the waveforms in three bands 0.16 kept in `analysis_shape`, copied into
    /// `analysis_band_wave` once, `batch` of the shape's rows at a time in key order, each batch a transaction of its own and
    /// the last one's last write the part's mark (`BAND_WAVE_MARK`). A start cut off goes on at the next from the last one
    /// copied: nothing else writes there before the mark, as the step runs before the pass and the pages. The shape is read and
    /// never written: a row rewritten is rewritten whole, its signals with it. It says it begins, and how many waves are apart
    /// at the first batch past every `BAND_WAVES_SAID` (W1), those of a start cut off counted. `after` hears each batch done but
    /// the last (what the tests cut it by). None: done before; else how many waves are apart now. Blocking.
    pub fn band_waves_apart(&self, batch: usize, after: &dyn Fn() -> Result<()>) -> Result<Option<u64>> {
        use cratarr_media::analysis::band_wave::BandWave;
        // Where it stands, read on a reader (H1), then each batch its own write_blocking (the writer let go between batches,
        // while `after` runs). The step runs alone, so nothing moves it between the two.
        let start = self.store.read_blocking("band_waves_apart", |db| {
            // SE2: catalogue.meta made as the catalogue, its file's owner.
            let meta_marked = crate::catalogue::as_catalogue(|| db.query_row("SELECT 1 FROM meta WHERE key = ?1", [BAND_WAVE_MARK], |_| Ok(())).optional())?.is_some();
            if meta_marked {
                return Ok(None);
            }
            let from: (i64, String) = db
                .query_row("SELECT folder, rel FROM analysis_band_wave ORDER BY folder DESC, rel DESC LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()?
                .unwrap_or((i64::MIN, String::new()));
            let apart = db.query_row("SELECT count(*) FROM analysis_band_wave", [], |r| r.get::<_, i64>(0))?.max(0) as u64;
            Ok(Some((from, apart)))
        })?;
        let Some((mut from, mut apart)) = start else { return Ok(None) };
        tracing::info!(target: "library", "0.17's step, part band_wave");
        let mut said = apart / BAND_WAVES_SAID;
        loop {
            let (next, added, done) = self.store.owned::<cratarr_media::Mark>().write_blocking(|tx| {
                let rows: Vec<(i64, String, Option<Vec<u8>>)> = tx
                    .prepare("SELECT folder, rel, band_wave FROM analysis_shape WHERE (folder, rel) > (?1, ?2) ORDER BY folder, rel LIMIT ?3")?
                    .query_map(params![from.0, from.1, batch as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                    .collect::<rusqlite::Result<_>>()?;
                let last = rows.len() < batch;
                let next = rows.last().map(|(folder, rel, _)| (*folder, rel.clone()));
                let mut added = 0u64;
                {
                    let mut put = tx.prepare("INSERT OR IGNORE INTO analysis_band_wave (folder, rel, form, band_wave) VALUES (?1, ?2, ?3, ?4)")?;
                    for (folder, rel, wave) in rows {
                        let Some(wave) = wave.map(BandWave) else { continue };
                        added += put.execute(params![folder, rel, wave.form(), wave.0])? as u64;
                    }
                }
                if last {
                    let all: i64 = tx.query_row("SELECT count(*) FROM analysis_band_wave", [], |r| r.get(0))?;
                    {
                        // SE2: catalogue.meta made as the catalogue, its file's owner.
                        let _catalogue = cratarr_core::db::owned::acting::<cratarr_catalogue::Mark>();
                        tx.execute("INSERT INTO meta (key, value) VALUES (?1, ?2)", params![BAND_WAVE_MARK, serde_json::json!({ "band_waves": all }).to_string()])?;
                    }
                    return Ok((next, added, Some(all.max(0) as u64)));
                }
                Ok((next, added, None))
            })?;
            if let Some(n) = next {
                from = n;
            }
            apart += added;
            if let Some(all) = done {
                return Ok(Some(all));
            }
            if apart / BAND_WAVES_SAID > said {
                said = apart / BAND_WAVES_SAID;
                tracing::info!(target: "library", band_waves = apart, "0.17's step: waveforms in three bands apart so far");
            }
            after()?;
        }
    }

    /// One of the shape's blobs worked out apart (`beats`, `bands`, `spectrum`), while the file is as it was analysed.
    fn shape_blob(&self, folder: FolderKey, rel: &str, column: &'static str) -> Option<Option<Vec<u8>>> {
        self.store.read_or_default("shape_blob", |db| db
            .query_row(
                &format!(
                    "SELECT s.{column} FROM analysis a JOIN files f ON f.folder = a.folder AND f.rel = a.rel {SHAPE_JOIN}
                     WHERE a.folder = ?1 AND a.rel = ?2 AND a.size = f.size AND a.mtime = f.mtime"
                ),
                params![folder.number(), rel],
                |r| r.get::<_, Option<Vec<u8>>>(0),
            )
            .optional()
            .ok()
            .flatten())
    }

    fn store_shape_blob(&self, folder: FolderKey, rel: &str, size: u64, mtime: i64, column: &'static str, blob: &[u8]) -> Result<bool> {
        let n = self.store.owned::<cratarr_media::Mark>().write_blocking(|tx| Ok(tx.execute(
            &format!(
                "INSERT INTO analysis_shape (folder, rel, {column})
                   SELECT ?1, ?2, ?5 WHERE EXISTS (SELECT 1 FROM analysis a WHERE a.folder = ?1 AND a.rel = ?2 AND a.size = ?3 AND a.mtime = ?4)
                 ON CONFLICT (folder, rel) DO UPDATE SET {column} = excluded.{column}"
            ),
            params![folder.number(), rel, size as i64, mtime, blob],
        )?))?;
        Ok(n > 0)
    }

    /// A present file's length as its tags were read (seconds, rounded up) and its sample rate: what a decode of it needs grows with
    /// them (SCENARIOS-AN1 AN1.2). None where neither is known. Blocking.
    pub fn length_of(&self, folder: FolderKey, rel: &str) -> Option<(u64, u32)> {
        let (ms, rate): (Option<i64>, Option<i64>) = self.store.read_or_default("length_of", |c| c
            .query_row(&format!("SELECT duration_ms, rate FROM files WHERE folder = ?1 AND rel = ?2 AND {PRESENT}"), params![folder.number(), rel], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
            .ok()
            .flatten())?;
        let secs = u64::try_from(ms?).ok()?.div_ceil(1_000);
        Some((secs, rate.and_then(|r| u32::try_from(r).ok()).filter(|r| *r > 0).unwrap_or(44_100)))
    }

    /// A present file's path, size and mtime (an analysis worked out when it is asked for). Blocking.
    pub fn file_to_analyse(&self, folder: FolderKey, rel: &str) -> Option<(PathBuf, u64, i64)> {
        let root = self.folders().get(folder).cloned()?;
        let (size, mtime): (i64, i64) = self.store.read_or_default("file_to_analyse", |c| c
            .query_row(&format!("SELECT size, mtime FROM files WHERE folder = ?1 AND rel = ?2 AND {PRESENT}"), params![folder.number(), rel], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()
            .ok()
            .flatten())?;
        Some((root.join(rel), size.max(0) as u64, mtime))
    }

    /// A file the analysis pass could not hear for `work` (`analysis`, `beat_this`), as it is (`size`, `mtime`) and at the work's
    /// `version` (SCENARIOS-AN1 AN1.5): left out of the pass's questions until the file or the version changes. Blocking.
    pub fn store_failed(&self, folder: FolderKey, rel: &str, size: u64, mtime: i64, work: &str, version: u32) -> Result<()> {
        self.store.owned::<cratarr_media::Mark>().write_blocking(|tx| Ok(tx.execute(
            "INSERT OR REPLACE INTO analysis_failed (folder, rel, work, size, mtime, version) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![folder.number(), rel, work, size as i64, mtime, version],
        )?))?;
        Ok(())
    }

    /// Present files that want an analysis: none yet, the file changed since (size or mtime), or an older version; and not marked as
    /// failed as they are now (AN1.5); newest first (by when the track was first seen), at most `limit`: (folder, rel, path, size,
    /// mtime). Blocking.
    pub fn unanalysed(&self, limit: usize) -> Result<Vec<(i64, String, PathBuf, u64, i64)>> {
        let folders = self.folders();
        let db = self.reader()?;
        let mut st = db.prepare(&format!(
            "SELECT f.folder, f.rel, f.size, f.mtime FROM files f
               LEFT JOIN analysis a ON a.folder = f.folder AND a.rel = f.rel
               LEFT JOIN analysis_failed x ON x.folder = f.folder AND x.rel = f.rel AND x.work = 'analysis' AND x.size = f.size AND x.mtime = f.mtime AND x.version >= ?2
               LEFT JOIN tracks t ON t.id = f.track
             WHERE {PRESENT_F} AND f.state = ?1 AND x.rel IS NULL
               AND (a.rel IS NULL OR a.size != f.size OR a.mtime != f.mtime OR a.version < ?2)
             ORDER BY t.born DESC, f.mtime DESC LIMIT ?3"
        ))?;
        let rows = st.query_map(params![READ, cratarr_media::analysis::VERSION, limit as i64], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?.max(0) as u64, r.get::<_, i64>(3)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (folder, rel, size, mtime) = row?;
            let Some(root) = folders.get(FolderKey::of_row(folder)) else { continue };
            out.push((folder, rel.clone(), root.join(&rel), size, mtime));
        }
        Ok(out)
    }

    /// The "analyse again" job (the 0.19 foundation): `files`' analyses kept as an older version, so the pass (`unanalysed`) works them
    /// out anew at its own pace, while what they show (tempo, waveform) stays until then. A file with no analysis is the pass's
    /// already. Returns how many were marked. Blocking.
    pub fn analyse_again(&self, files: &[(i64, String)]) -> Result<usize> {
        self.store.owned::<cratarr_media::Mark>().write_blocking(|tx| {
            let mut st = tx.prepare_cached("UPDATE analysis SET version = 0 WHERE folder = ?1 AND rel = ?2")?;
            let mut marked = 0;
            for (folder, rel) in files {
                marked += st.execute(params![folder, rel])?;
            }
            Ok(marked)
        })
    }

    /// The analysed present files whose genre tags take another tempo rule split than as written (`analysis::rule_changes`: as
    /// written is how the pass read them before 0.18.4; split is how it reads them since, `genres_of_file`, by their folder's
    /// encoding, the one split): the "analyse again" job's set, by (folder, rel). Blocking.
    pub fn tempo_changed_by_split(&self) -> Result<Vec<(i64, String)>> {
        let rows: Vec<(i64, String, String)> = {
            let db = self.reader()?;
            let mut st = db.prepare(&format!(
                "SELECT t.folder, t.rel, t.value FROM tags t
                   JOIN files f ON f.folder = t.folder AND f.rel = t.rel
                   JOIN analysis a ON a.folder = f.folder AND a.rel = f.rel AND a.size = f.size AND a.mtime = f.mtime
                 WHERE {PRESENT_F} AND t.name = 'genre' ORDER BY t.folder, t.rel, t.n"
            ))?;
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?
        };
        let mut written: std::collections::BTreeMap<(i64, String), Vec<String>> = std::collections::BTreeMap::new();
        for (folder, rel, value) in rows {
            written.entry((folder, rel)).or_default().push(value);
        }
        let rules = self.folder_rules.read().unwrap_or_else(|p| p.into_inner());
        Ok(written
            .into_iter()
            .filter(|((folder, _), values)| {
                let split = rules.encoding(FolderKey::of_row(*folder)).words_of(values.iter().map(String::as_str));
                cratarr_media::analysis::rule_changes(values, &split)
            })
            .map(|(file, _)| file)
            .collect())
    }

    /// How many present files have an analysis that is up to date, of how many (the pass's progress). Blocking.
    pub fn analysis_counts(&self) -> Result<(u64, u64)> {
        let db = self.reader()?;
        let (done, all): (i64, i64) = db.query_row(
            &format!(
                "SELECT count(a.rel), count(*) FROM files f LEFT JOIN analysis a
                   ON a.folder = f.folder AND a.rel = f.rel AND a.size = f.size AND a.mtime = f.mtime AND a.version >= ?2
                 WHERE {PRESENT_F} AND f.state = ?1"
            ),
            params![READ, cratarr_media::analysis::VERSION],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok((done.max(0) as u64, all.max(0) as u64))
    }
}
