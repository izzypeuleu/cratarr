# Interface text

The text Cratarr shows people, in the page, the desktop app and the Android app: where it lives, how the server's messages reach
it, and how a language is added. One rule at a time, each with its id (see [rule ids](README.md#rule-ids)) and the decision it
comes from.

## TX-1 Every text lives in a catalog

Planned: 0.19.

Every text the page shows is a message in a catalog, under a key, never written into a component. The default catalog is English,
in American spelling. A language is one catalog file: adding one changes no code. The page uses Paraglide JS, which compiles each
message into a typed function, so a message missing from the default catalog fails the build. The desktop app shows the page and
so the same catalog; the Android app's own few texts are Android string resources, in English.

- **Given:** the page's components, and a message `record.copies` with a form for one ("1 copy") and for more ("# copies").
- **When:** the page is built and shows a record with one copy, then one with three.
- **Then:** it reads "1 copy", then "3 copies"; a component that names a key the catalog lacks fails the build.
- **Never:** a text written into a component; two catalogs holding one message.

From: the owner, 2026-12-02 (by question: Paraglide JS, the catalog plus its guard).

## TX-2 The server sends keys, the page words them

Planned: 0.19.

What the server tells a person (an error, a notice, a job's state) it sends as a message key and its values, part of the server's
typed contract with the page. The page words it from its catalog, in the person's language. The server's own log stays plain
English, for the administrator.

- **Given:** a copy that fails to move.
- **When:** the server tells the page.
- **Then:** it sends `copy.failed` with the record's id and title; the page shows the catalog's text for it; the server's log says
  in English what failed and why.
- **Never:** finished text in a message to the page; a key the page's catalog does not hold (the contract's types catch it).

From: the owner, 2026-12-02 (by question: the page renders the server's keys).

## TX-3 No new hard-coded text

Planned: 0.19.

A check fails on any text a component shows that is not a catalog message. A text that is no language's (a symbol, a number, a
name from the library) is marked as such where it is written.

- **Given:** a component that shows the literal "Saved".
- **When:** the checks run.
- **Then:** the check fails, naming the file and line.
- **Never:** a hard-coded text passing; a library name (an artist's, a record's) taken for interface text.

From: the owner, 2026-12-02 (by question: the catalog plus its guard).

## TX-4 Dates and numbers in the person's way

Planned: 0.19.

Dates, times, numbers and durations are formatted by the browser's standard formatting (`Intl`, from Unicode's CLDR data) for the
person's language, never by hand.

- **Given:** a play at 2026-12-02 14:30 and a library of 12,345 tracks.
- **When:** the page shows them in English (United States).
- **Then:** "Dec 2, 2026, 2:30 PM" and "12,345", as the standard formatting gives them.
- **Never:** a date or a number put together by hand.

From: the owner, 2026-12-02 (the catalog's foundation).

## History

- The owner, 2026-12-02: asked for American spelling everywhere, chose to start with this foundation, so that American English is
  the default catalog's content and other languages come as files.
