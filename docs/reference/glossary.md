# Glossary

The words Cratarr's documentation, interface and code use, each with one meaning. Where a word has a common second meaning, the
entry says which name the other meaning goes by. Each entry cites the decision that settled it.

The documentation uses American spelling; a label in the interface is quoted exactly as it reads there.

## Copy

One folder's files of a [record](#record). A record you have has one or more copies, one in each library that holds it, and one of
them plays. A copy takes the record's tracks: its files are the same tracks, never tracks of their own.

From: [decision 0101](../decisions/0101-own-music-one-track-id-library-on-the-device.md), and
[records and copies](../explanation/records-and-copies.md).

## Crate

A dynamic playlist: a cross-section of the library worked out each time it is looked at, by playlist membership, favorites,
genre, year, plays and the like. Some are always there ("Favourites", "Unlisted"); the rest are made by a person. Only crates are
dynamic; a [playlist](#playlist) never is.

Not a Rust crate: in these pages, Rust's unit of code is "a Rust crate" or "a package", never "a crate" alone.

From: [decision 0024](../decisions/0024-crates.md).

## Decision

A dated record of a choice, in [decisions](../decisions/README.md), with its reasons. A decision is never rewritten: a newer one
supersedes it and says so, and the older one stays.

## Fact

Something Cratarr knows of a record, a track, an artist or a label (its title, year, type, words), kept with where it came from.
Cratarr's facts are the truth; the files mirror them, written only where the person chooses.

From: [decision 0097](../decisions/0097-words.md).

## Incoming

A library's setting: the library a fetcher fills. Only Incoming's records are new; "Keep" moves one into a main
[library](#library).

From: [decision 0096](../decisions/0096-libraries-equal.md).

## Library

One music folder Cratarr serves, of one kind: a main library, someone's [own music](#own-music), or [Incoming](#incoming).
Libraries are equal: there can be any number of main libraries, each with its own name, color and naming.

Two other things go by their own names, never "the library" alone:

- **the served library:** Cratarr's index of every library, as players and the OpenSubsonic API see it;
- **a device's library:** the index a device keeps of the libraries, to work on its own.

From: [decision 0096](../decisions/0096-libraries-equal.md),
[decision 0101](../decisions/0101-own-music-one-track-id-library-on-the-device.md).

## Own music

An account's own library: a folder of that account's own, made at its first use, switched on or off per account.

From: [decision 0101](../decisions/0101-own-music-one-track-id-library-on-the-device.md).

## Playlist

A list of tracks a person keeps, in the order they keep it. Playlists live in Cratarr's database; `.m3u` files are an export for
other software. A playlist is never dynamic; a [crate](#crate) is.

From: [decision 0096](../decisions/0096-libraries-equal.md).

## Record

Cratarr's own record of a release, whether anyone has it or not: its id, title, artist, year and type, and its
[references](#reference). A record in a library is a record with [copies](#copy). A missing record, a request and a fetch all
point at the same record.

"Album" is a source's word (a Bandcamp album, an OpenSubsonic album); Cratarr's own is a record.

From: [decision 0100](../decisions/0100-cratarrs-own-records-artists-labels.md).

## Reference

What identifies a record, an artist or a label at a [source](#source): a MusicBrainz release group or release, a Discogs master or
release, a Bandcamp album page. A record can hold several; one counts. No source ranks above another, and none is required.

From: [decision 0100](../decisions/0100-cratarrs-own-records-artists-labels.md),
[decision 0105](../decisions/0105-no-source-ranks-above-another.md).

## Source

Where music or facts come from: a music source (Cratarr's own libraries, a media server) or an outside source (MusicBrainz,
Discogs, Bandcamp, and the others in [outside sources](spec/outside-sources.md)).

Never source code: Cratarr's own code is "the code".

## Words

A record's genre, style, mood and tags, kept in one store with their sources. A track reads its record's words and its own where
they differ.

From: [decision 0097](../decisions/0097-words.md).
