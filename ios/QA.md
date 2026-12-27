# Cratarr for iPhone — the checks only ears and a device can make

`ios/CratarrTests` proves the code: 432 tests on `main`, every one of them runnable on this Mac with no server, no
sign-in and no phone. What a test cannot say is whether the result *sounds* right, and what this Mac cannot say is
whether an app survives the screen locking. This file holds exactly those checks, in the order they can be made, with
what to listen for and what a simulator can never tell you.

A row is signed by the owner; an unsigned row is a check nobody has made. Say what you heard, in your own words —
"seemed fine" is a row, "gapless" is a claim.

## What the simulator can and cannot show

| | |
|---|---|
| **can** | whether a queue plays, whether track 2 starts at its own level, whether a seek inside an MP3 lands where asked, whether the joins are silent, what the page's player bar and the tile say |
| **cannot** | the lock screen (the simulator has none), backgrounding (it does not suspend the app the way a phone does), the car, the local-network prompt, and the background `URLSession` handoff |

So: everything about the *audio* is checkable here; everything about the *phone* is not.

## What the app does now, measured (2026-12-26)

Two things to know before you put the speaker on, both measured on this Mac rather than assumed:

- **The clock is the track's own.** Until #64 the page drew every track after the first at its own end: the
  position was the frames the whole queue had played (measured `index=1 pos=80000 dur=80000` for an 80 s track,
  frozen), because `AVAudioPlayerNode`'s clock counts from when the node started and a track boundary does not
  restart it. It now reports the item's own position, and a pause holds the place the sound stopped at instead
  of 0:00.
- **The line that looks like the app flooding the page is not the app.** `Message send exceeds rate-limit
  threshold and will be dropped. { reporterID=0, rateLimit=32hz }` comes from `com.apple.audioanalytics`, the
  Core Audio analytics reporter, which cannot reach `audioanalyticsd` in the simulator (`Invalidation handler:
  Connection cannot be formed`). One burst of ~32 lands at each `AVAudioEngine` start — one play — and it is
  that reporter's own messages being dropped, not ours. In the same log the app's report to the page is
  **1.001 s apart**, and a page message is applied the moment it is tapped. Nothing of the page's is lost.

**The first note no longer waits for the queue.** Measured on this Mac (a loopback server delaying every request
by 200 ms, five tracks): one fetch before the first note, where it used to be five, and the rest of the queue is
fetched behind the sound — one item per turn, appended onto the standing schedule, so the join is still made in
the schedule. A pause pressed while the tail arrives is felt between two items instead of behind all of them, a
held queue stops filling, and a track that cannot be fetched behind the playing one is stepped over rather than
stopping the sound. So a generated playlist is now a fair thing to press play on.

## Prerequisites

1. **A signed-in server address.** The app talks to your own Cratarr. Build it in with:

   ```sh
   cd ios
   export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
   xcodegen generate
   xcodebuild -scheme Cratarr -destination 'platform=iOS Simulator,name=iPhone 17' \
     -derivedDataPath build/sim CRATARR_SERVER_URL=http://<your-server>:8082 build
   xcrun simctl install booted build/sim/Build/Products/Debug-iphonesimulator/Cratarr.app
   xcrun simctl launch booted app.cratarr.ios
   ```

   Installing over an existing copy **keeps the app's data**, so a session you already signed in stays signed in.
   Never commit the address: it is a build setting, not a file.

2. **One library you know by ear.** A three-track queue from one album, and at least one MP3 in it (the seek check
   below needs a real MP3 — a lossless track is repackaged as fragmented MP4 and seeks differently).

3. **The speaker, not headphones.** Levelling and gapless joins are judged against the previous track; both are
   easier to hear on a fixed output.

## The checks, in this order

Tick them as you go. Each one names what the code does, so a failure has a place to land.

### 1. A three-track queue, and track 2 at its own level

Start a queue of three tracks and let it run past the first boundary.

- **Listen for:** track 2 starting **at its own level** — a quiet track after a loud one must not jump; a loud one
  after a quiet one must not stay quiet. Levelling decides a level at a track's *start* (LV1), so the change happens
  exactly at the join and nowhere else.
- **Watch for:** the page's player bar and the tile naming **track 2**, with track 2's duration — not track 1 at its
  last frame.

### 2. A seek inside an MP3

While an MP3 plays, drag the progress bar to a place in the middle, then seek backwards once.

- **Listen for:** the sound starting **where you asked**, with no short silent run at the front.
- **Watch for:** the track not being passed over (the old bug: a seek near the end scheduled a segment of no length
  and the player advanced).

### 3. Gapless

Let one track end into the next without touching anything.

- **Listen for:** no silence at the join — the tail of one going straight into the head of the next.
- **Watch for:** nothing being re-scheduled; the boundary moves the state, it does not rebuild the schedule.

### 4. The tile and the page agree

- **Watch for:** the tile naming the track that plays, changing when the track changes, and **not** being rewritten
  once a second (it is published on change: item, pause, duration, artwork, and after every op).

## What the tests already prove, so do not spend the ear on it

| claim | where it is proven |
|---|---|
| the page's messages are handled one at a time, in order | `PlaybackWiringTests` (the turnstile) |
| an MP3 seek lands inside the asked window, 25 times, on a real VBR file | `SeekTests` |
| a level is decided at a track's start and held to its end | `LevellingTests` against `shared/rules.json` |
| the joins carry no inserted silence (offline render, sample counts) | `AudioFetchTests`' probe gate |
| the app's own requests carry the page's sign-in | `CookieTests` (a loopback server that answers `401` without it) |
| the tile is published on change only | `PlaybackWiringTests` (five ticks move the position and publish nothing) |
| the position, the length and a pause's held frame are the **playing item's**, not the queue's | `ItemClockTests` (a real boundary on the real engine, and a second queue after one) |
| a pause reports where the sound stopped, and a tick after it does not move that | `ItemClockTests`, `PlaybackWiringTests` |
| the device's own scrobble sign-ins, the report the page draws, and what waits | `ScrobblerTests` (a fake transport; the Keychain is an in-memory one) |
| the place the page asks for, and what this device played here | `LocationKindsTests`, `DevicePlaysTests` |

**Parked, 2026-12-27.** No lane can sign a row: a row is the owner's. Rows 1-6 need an ear at the Mac,
rows 7-9 a device, rows 10-11 the owner's own keys — so the matrix ships parked and stays parked until
the owner's walk.

## Rows

| # | check | what was heard / seen | who | when |
|---|---|---|---|---|
| 1 | three-track queue, track 2 at its own level | | | |
| 2 | seek inside an MP3, forwards and back | | | |
| 3 | gapless at the joins | | | |
| 4 | tile names the playing track, rewritten only on change | | | |
| 5 | the MP3 seek ear-check, 25 seeks 25 play (Gate P3's `grep -n "seeks:" ios/QA.md` anchor: seeks:) | | | |
| 6 | A/B loudness against the web player (P3.5) | | | |
| 7 | lock screen, on a device | | | |
| 8 | background survival, on a device | | | |
| 9 | the car, on a device | | | |
| 10 | a ListenBrainz sign-in kept here, a scrobble from the app arriving (needs the owner's token) | | | |
| 11 | a Last.fm sign-in completing through its own page and coming back to the app (needs the owner's key) | | | |
