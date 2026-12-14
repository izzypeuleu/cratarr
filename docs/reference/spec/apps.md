# Apps and devices

The living specification of the Android app, the desktop app, the page in a browser, a device's own library: what Cratarr does
now, one rule at a time. A rule cites the decision it comes from; a rule not built yet carries its target version ("Planned:
0.20") until it ships.

## Rules

The rules move here from the decisions and the plan's scenarios, area by area; outside sources first.

### APP-1 The Library's types picker shows what it leaves out

A type the Type rows leave out shows in the picker struck through in the destructive colour, as a crate's sentence strikes its
left-out words, and its round mark is a destructive one where a type taken in has its tick. From off, a tap takes a type in and a
long-press leaves it out; either gesture on a type taken in or left out turns it off again. Nothing in the picker drops a Type row
it does not change.

Why: a "not Classical" row ticked nothing and read "Selected types"; a pick or a long-press dropped it.

Planned: 0.19 (0.19's changes).

- **Never:** a "not" row dropped by a gesture on another type; a left-out type shown as off.

From: the owner, 2026-12-03 (evening).

### APP-2 A record card is placed by hand

The View sheet has one row, Basic, Advanced or Debug (Debug for administrators). Basic is today's sheet; at Advanced and Debug the
card editor sits below Layout, Size and Dates: a live preview of one card whose lines and cover are drop targets (a drop above,
between or below the lines makes a new line), over a tray of chips. Everything but the title, the artist, the cover and the menu
is a chip that snaps into place, the heart and the playing mark among them; a chip in the tray is hidden. Offered: health line,
quality and format, track count, added, year, library dots, the cover's play button, length, plays, last played, rating, genres,
release type and label; at Debug too, the record's sources and links, and its catalog state (merged or retired, how its credit
was set, its pending jobs). The list and the grid each keep their own card, each with a Reset to default; the table keeps its
column picker. Built on svelte-dnd-action.

Planned: 0.20.

- **Never:** a toggle list for the card; the editor in a sheet of its own; the heart or the playing mark with a sheet of its own; Debug's chips offered to an account not an administrator.

From: the owner, 2026-12-03 (evening).

## History

The decisions and scenarios this area's rules came from, linked as they move here.
