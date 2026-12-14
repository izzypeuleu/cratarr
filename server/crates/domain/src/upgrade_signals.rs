//! The analysis detail in its own file (SCENARIOS-AN2 AN2.1): what 0.18's step does with each `analysis_shape` row's signals (the
//! visuals', the column `bands`). Pure: the store hands in the row's signals, the file's row now and the analysis row now.

/// The file's row as the catalogue has it now: its size and mtime, and whether it is gone (its disk away, its row kept).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileNow {
    pub size: i64,
    pub mtime: i64,
    pub gone: bool,
}

/// The analysis row now: the size and mtime of the file it was worked out from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Analysed {
    pub size: i64,
    pub mtime: i64,
}

/// Why a row goes whole (data, never words).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropWhy {
    /// No `files` row at its folder and path: nothing can ever be served from it (production's 550).
    NoFile,
}

/// What the step does with a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carry {
    /// Its signals go to the signals' own file: today's readers would serve them.
    Carry,
    /// Stays as it is; its signals, if any, are not carried (none, stale, or of an older format).
    Leave,
    /// Goes whole.
    Drop(DropWhy),
}

/// What becomes of a row: `signals` its blob (none: no signals), `file` the file's row now, `analysed` the analysis row now,
/// `format` the signals' current format byte (`Signals::FORMAT`). Carried only what today's readers would serve: signals of the
/// current format (an empty blob counts as current, as they read it), of the file as it is now (the analysis' size and mtime the
/// file's), whether the file is gone for now or its library switched off. A row with no file row goes whole.
pub fn carry(signals: Option<&[u8]>, file: Option<FileNow>, analysed: Option<Analysed>, format: u8) -> Carry {
    let Some(file) = file else { return Carry::Drop(DropWhy::NoFile) };
    let Some(signals) = signals else { return Carry::Leave };
    let current = signals.first().is_none_or(|f| *f == format);
    let as_now = analysed.is_some_and(|a| a.size == file.size && a.mtime == file.mtime);
    if current && as_now { Carry::Carry } else { Carry::Leave }
}
