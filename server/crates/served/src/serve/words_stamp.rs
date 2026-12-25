//! The words' stamp, below the app (moved from `app::words`, which keeps its name): the served library's view hands it the
//! catalogue (`view::ServeView::words_stamp`).

/// What the merge is made from, cheaply: when a build last built something (a build of no folder changes no word, issue #12, nor
/// does one for the genres the merge itself gave), and the words and the album tags as kept.
pub fn stamp(serve: &crate::serve::Serve) -> i64 {
    let words = serve.userdata.words_stamp().unwrap_or(0);
    serve.facts_changed_at().wrapping_mul(1_000_003).wrapping_add(words)
}
