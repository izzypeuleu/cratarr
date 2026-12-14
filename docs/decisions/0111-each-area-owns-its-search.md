# 0111: Each area owns its search

- Status: accepted (the owner, 2026-12-04, in a talk on search's scopes; its version by question: an item of its own after 0.19)
- Date: 2026-12-04
- Builds on: 0072 (search), the reveal rule (lib/reveal, the owner 2026-10-30)
- Amends: 0072's deep find (a set found by what it holds opened narrowed to the words)

## Context

The page and the panel share one search: one set of words and one scope (page or global) for the whole app. Every pill reads and
writes the same words. That one shared state is behind a cluster of bugs the owner found:

- On a wide window, typing in either pill filters both areas.
- On a phone, a panel covers the page, but the page's words stay in force under it. The search clears on a page change, and
  opening a panel is no page change. So the words linger: a result's menu (Go to album, artist, genre, Sounds like) opens with
  them still there and global still on. Only the plain result tap clears them, by a call placed at that one site.
- A set found deep opens narrowed to the words, so it seems to hold one track, and the page's scope is taken without being
  chosen.
- Filtering a mixed panel (a record with its credits and About, an artist with its sections) is ambiguous: what filters and
  what stays?

The owner weighed one field for a whole wide window, which searches the area last touched, and turned it down as too hard to
read. Two pills, one per area, are explicit and leave nothing hidden.

## Decision

1. **Each area owns its search: its words and its scope.** An area is the page or the panel. Nothing typed in one reaches the
   other.
2. **One pill per area showing.**
   - On a wide window with a panel beside the page: two pills, each in its own area's bar.
   - On a phone, or with the panel full screen: one area shows, so one pill, searching what shows.
   - When the panel goes back beside the page, the page's pill returns with its words as they were left.
3. **Global is its own layer.** It opens from a pill's globe, over the area it was started from. Leaving it (the globe, Back)
   returns to that area with its own search as it was.
4. **Filter or find, by what the area is.**
   - Pure long lists (the Library, the Crates page, Downloads) filter: there, narrowing is the point.
   - Every other area finds and marks: a record, an artist, a playlist, a crate, Settings' parts, Info, Insights. The pill
     scrolls to the first match and marks every match; nothing is filtered out.
   - The popover under the pill (lib/NothingPopover's place) says "2 of 7", with up and down to step through the matches, or
     "Nothing found" as today. On a phone, the keyboard's search key steps to the next match.
5. **Where there is nothing to find, the pill is global only.** This covers graphs such as the Insights map and the visuals'
   patch graph. Its words read "Search everywhere", with no globe to toggle. The patch graph's own module picker stays: it is a
   local field for choosing, not the area's search.
6. **A result opens whole.** A result found deep (by what it holds) opens as a found track does: whole, scrolled to its first
   match, every match marked. It never opens narrowed to the words. This amends 0072.
7. **Each area's words are kept with its own history.**
   - Back closing the panel shows the page's search untouched; nothing restores it, since nothing cleared it.
   - Each step in the panel's trail keeps its words, which Back brings back.
   - Back from a result opened from global returns to the global results, and once more to the area it was started from.
8. **Local fields in sheets and pickers stay as they are**, matching through the one matcher (0.19's changes): Find a word,
   Find an artist, the filter's words step, the queue sheet.

## Consequences

- One search state per area replaces the shared one (`pageView.query`, `globalSearch.scope`). Every pill is bound to its own
  area's state.
- Leaving a search needs no call at each site any more. A panel's step opens with the panel's own state for that step, and the
  page's state is untouched by it.
- Find-and-mark reuses the reveal rule: one mechanism for deep finds and for finding in an area. It marks several matches,
  where reveal marked one track.
- What this leaves to fixes of their own (0.19's changes): global kept when it finds nothing; a result whose place already
  shows (lib/navStep: nothing moved, so the tap seemed to do nothing).
