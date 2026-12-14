# 0110: Linked by id = named by it; 0105 governs descriptions

- Status: accepted (the owner, 2026-12-03, by question while deciding SCENARIOS-MN); 0.18.7
- Date: 2026-12-03
- Builds on: 0105 (no source ranks above another), 0097 (words: hand > files > services), 0104 (the domain core)
- Scopes: 0105, to descriptions. It does not overturn it.

## Context

A Brahms concerto's third movement showed two names. The record page showed MusicBrainz's "III. Andante – Più adagio". The
player showed the file's title tag, "…op. 83: III. Andante". The owner: "There is a mismatch in the title here. I'm missing the
adagio part," and every view should show one name.

Naming the movement by MusicBrainz looked like ranking MusicBrainz above the file, against 0105 ("one music metadata provider is
not more important than any other") and words' order (hand > files > services). It isn't a ranking. The track is linked by id to
one MusicBrainz work, and that work has one name.

## Decision

1. **Identity: linked by id = named by it.** A track, artist or work linked by id to an entity carries that entity's name in
   every view. A movement linked to its MusicBrainz work is named by that work's title, wherever the track stands alone.
2. **Descriptions stay under 0105:** tracklists, versions and words. Files come first and no service wins by itself.
3. **The hand beats both.** A name set by hand wins over the linked name and over the file's.
4. **Which link names a track (the owner: "Classical: work; else recording"):** a classical record's track carries its work's
   name, because classical's identity is the work. Every other track carries its MusicBrainz recording's name. A classical medley
   (two or more works) is still linked to one recording, so it carries the recording's name.
5. **The file names a track only where no single link of the right kind exists:** no recording id; or, on a classical record,
   neither one work nor a recording; or a linked name not read yet.
6. **One rule, one place.** The name is chosen by one pure rule (`shown_title`), stored where it's derived (one writer), and
   read by every view. A view never chooses a source.

## Consequences

- **0.18.7 ships the classical half** (SCENARIOS-MN): a classical record's track with exactly one MusicBrainz work shows that
  work's title on the record page, in the player, queue, notification, car, desktop media controls, Subsonic clients and
  scrobbles. Files are never written.
- **The recording half lands with 0.20's identity work:** every other track named by its MusicBrainz recording, and a classical
  medley by its recording. Until then those keep the file's title. The same pure rule (`shown_title`) takes the recording's name
  as its next argument, and the stored fact grows a recording's title. No second rule.
- Copies that leave the server (Opus copies, MP3 forms, exports) still carry the files' own tags until the foundation gives
  every tag of a copy its shown fact together.
- Artists linked by id already follow this rule (CI, MATCH). Later cases follow it without another decision.
