# iOS — decisions

Why the iPhone app does a thing the way it does, dated, one section each. The upstream repository's
`docs/decisions/` are Cratarr's own and are never edited here; these are the app's, in the same shape
(decision 0112: a decision says why, and a later one supersedes it and says so — it is never rewritten).

---

## D1 — 2026-12-26: the page reads what the app keeps over a loopback address, not a proxy scheme

**The question, which S5 left open.** The app keeps Cratarr's library index on the phone
(`Store/DeviceIndex.swift`, `/api/index` fetched with the page's sign-in) and reports it as
`device-index`. On Android the page reads that copy from the app's own server, same origin, at two
paths: `GET /__device/index` (the bytes, `X-Cratarr-At`) and `GET /__device/answer?ask=…`
(`web/src/lib/deviceIndex.svelte.ts:96`, `deviceAnswers.svelte.ts:17`). On iOS the page is loaded from
the server's own `http(s)` origin, and `WKURLSchemeHandler` only intercepts requests for a scheme the
app registered — a `fetch('/__device/index')` inside the page goes to Cratarr's server and 404s. Two
ways out were named: a scheme handler that proxies the whole page, or a loopback HTTP server.

**Decided: the loopback server.**

A proxy scheme handler means loading the page from a scheme of the app's own. That moves the page's
origin, and with it: its cookies (the app's own jar and the WebView's would stop being the same
sign-in, which is what #61 fixed), its `localStorage` (where the page keeps its preferences and its
queue), its service-worker scope, and every subresource with a relative or absolute `http` URL — the
`<audio src>` stream with its `Range` requests, the index's `index.wasm` fetch, and the page's
event stream. Each of those would have to be proxied, correctly, with range and streaming semantics,
before the app worked at all. A loopback server leaves all of it untouched: the page keeps the origin
it has, and only the two `/__device/*` paths move to a second base.

**The shape.** A listener bound to `127.0.0.1` on an ephemeral port, started with the shell, serving
only those two read-only paths; anything else is `404`. The page learns the base because the app
writes it before the page runs — a document-start user script setting `window.__cratarrDeviceBase`
(the same seam `page-prefs` already uses to write the stored preferences into `localStorage` before
the page's own code executes). The page's two constants become the base, or nothing: in a browser
`inApp` is false and the base is empty, so the paths resolve exactly as they do today. No CORS
preflight, because both are simple `GET`s; the listener echoes `Access-Control-Allow-Origin` for the
page's own origin anyway, so a change of shape does not silently break.

**Trade-offs, named rather than hidden.**

1. **Mixed content, if the page is ever served over `https`.** Over plain `http` from the owner's LAN
   the loopback fetch is same-scheme and there is nothing to ask. Over `https` it is a mixed-content
   fetch to `http://127.0.0.1`; the web security spec calls loopback a potentially trustworthy
   origin and WebKit follows that, but **this has not been measured on iOS here**, so an `https`
   deployment must measure it before the feature is called supported there.
2. **A listener on the phone.** Bound to loopback only, ephemeral port, no UDP, two read-only paths,
   no credentials in the response — but it is a socket that did not exist before.
3. **A second base to keep.** Two lines in the page (`deviceIndex.svelte.ts`, `deviceAnswers.svelte.ts`)
   and one injected script in the app. A page-side reader that is not given the base keeps going to
   the server, which is the present behaviour, so the failure mode is "no offline reads", not a wrong answer.
4. **Chosen before built.** This is the decision, not the code: the decision is cheap to state and the
   code is not, and every later lane gets to argue with a written trade-off instead of with a mood.
   The building lane: `LoopbackServer` under `Cratarr/Web/`, the document-start script that sets the
   base, the two page lines, and tests on the server's routing (`/__device/index` with its header,
   `/__device/answer` with its `ask`, everything else `404`) and on the base reaching the page.

**What this decision does not say.** Nothing about a background look on iOS (there is no WorkManager;
a `BGTask` is its own decision) and nothing about serving anything other than those two paths.

---

## D2 — 2026-12-27: the queue sheet is not windowed until a tick is measured

**The question.** The owner reports the app is "slower the more tracks are queued". `PLAN.md`'s S10 named the
suspicion in `web/src/lib/QueueSheet.svelte` — `count` (`:75`) and `lines` (`:258`) are rebuilt on every player
report, and every row is rendered, with no window — and its gate: measure opening the sheet and pressing a row on a
long queue against a short one, then cut only if the pair moves.

**Measured 2026-12-27**, WebKit 2370 at 390×844 (the engine family the app's web view is, the size the owner uses),
Playwright against a throwaway server on the repository's own fixture library: the page's own player
(`playQueue`) started on 5, 25 and 51 real tracks — all the fixtures hold — and the sheet opened from the player's
own `Queue` button. Three runs each, medians:

| rows | open: press → last row laid out | press a coming row: press → painted |
|---|---|---|
| 5 | 18 ms | 83 ms |
| 25 | 28 ms | 94 ms |
| 51 | 53 ms | 95 ms |

Opening grows with the queue, about **0.75 ms a row**, so a 199-row sheet is ~160 ms of row work on this machine.
Pressing a row does not grow with it; what moves between 83 and 95 ms is the track it starts. The sheet's own entry
paint costs 114–143 ms at every size — larger than the row work it holds at 51 rows — and the frame times while it
is open (20 ms at p50, 22 ms at p90, at both 5 and 51 rows) are an **idle baseline with no 1 Hz tick arriving**: they
say the sheet is not busy on its own, not that a player report is free. The measuring script and its nine raw runs
are kept in `~/.hermes/notes/cratarr/queue-cost/` (`node queue-cost.mjs webkit 51` against a fixture server on
`127.0.0.1:5510` and the page on `5511`), one engine at a time.

**What was not measured, and why that is the decision.** The per-tick cost, which is the half the owner's report is
about. A browser cannot show it: the page's own player stops at its first track in headless WebKit (`paused` came
back `true` at 2.98 s of a 3 s track), and the app's 1 Hz `player` report is not reachable from the page. So there
is no before/after pair for a tick, and this decision does not cut on a hunch: **no window, no memoised sums, until
a tick is measured.** A window is not a neutral change — it changes what a person sees — and `PLAN.md`'s rule is
that a performance claim without its measured pair is a story.

**What would settle it.** One iOS `XCTClockMetric` body that holds the sheet **open across several player reports** on
a long queue and on a short one, so the measured work is the tick's and not the open's (the UI suite already drives
the deployed page), or the stand-in (`web/e2e/standin.mjs`) answering a player state so the page can be ticked at
1 Hz from a browser. Either gives the pair; then S10's three lines follow, and nothing else does.

---

## D3 — 2026-12-27: the prefetch keeps a window of three, and a tap cancels the download it interrupts

**The question.** The owner, twice in one morning: *"i still feel wer have big problems as soon as there is a
long queue, eerything freezes and stops working well"*, and then *"with 16 tracks in the queue it already
happens … with 3 in queue works fine so it really must be a queue problem"*. Sixteen is small, so this was a
threshold, not a length.

**Measured 2026-12-27, in the app's own layer** (`PlaybackWiringTests`, a loopback server that holds its answer
for 1 500 ms; the fetch path is the real `TrackFetcher`): a `pause` sent while the next track was downloading
was applied after **1 516 ms** — the whole download — and sixteen queued tracks cost **16 requests and 15
appends** before the loop stopped. Both are the same mechanism: the prefetch ran one item per turn of the
turnstile the page's messages queue in (`PlaybackModel.prefetchStep`), each turn fetched a whole file
(`AudioController.prefetch` → `TrackFetcher.fetch`, which reads the body one byte at a time — its own comment
says so), and `owedTail()` returned **every** index after the playing one, so the chain was never idle. Three
tracks fit in the audio already scheduled; sixteen did not, and every tap waited behind a download.

**Decided: a window of three ahead, refilled by the boundary, and a tap cancels the step it interrupts.** The
window is the owner's own "3 in queue works fine", and nothing is lost by it — `prefetch(_:)` still fetches any
owed index, so the loop defers work, it does not drop it. Cancellation is safe because the fetcher already
treats it as a first-class outcome: the partial file stays on disk as the resume input. Measured after:
**5 ms** for the same pause (19 ms on an earlier run of the same body), and **4 requests / 3 appends** for
sixteen tracks.

**What this decision does not say.** Nothing about the fetch's throughput. The byte-at-a-time read is the other
half of the same report and is still open: it makes a window forgiving rather than load-bearing, and it is its
own change with its own before/after pair. Nothing about the page's queue sheet either — that is D2, and its
own measurement still stands.

---

## D4 — 2026-12-27: a track's body is read in the chunks the session delivers, and its guard is relative

**The question D3 left open.** D3 bounded the prefetch to a window of three and said in as many words that it says
nothing about the fetch's throughput: the read was still `for try await byte in stream` (`TrackFetcher.swift:218`
and `:294`), one async suspension per byte, and that change was to be "its own change with its own before/after pair".

**Measured before.** On the iPhone 17 simulator, 2 MiB through the old loop: **0.115 s = 18.3 MB/s**, against
**22.6–30.3 MB/s** for a bare `URLSession.bytes(for:)` per-byte loop over the same body with no file writes — so the
loop was about 1.2× slower than the async machinery alone, and the machinery is the cost. On this Mac the same code
measured **0.13 MB/s** (8 MiB in 63.3 s), a hundredfold difference from the simulator for the same loop; that host
number is why the guard was first written as an absolute 3 s threshold, and why it was green on the code it exists
to condemn.

**Decided: one `URLSessionDataDelegate` per request** (`Audio/BodyChunks.swift`) yields the `Data` chunks the session
already produced, and both `fetch` and `fetchWind` consume those instead of bytes. Same file, same flush windows
(256 KiB; 32 KiB for the wind), same range / `416` / `Content-Range` / truncation logic, and the partial file on
cancel is still the resume input. `download(for:)` was considered and dropped: its file appears only on completion,
so a cancelled 50 MB download would leave nothing to resume.

**Measured after**, same simulator, 8 MiB: fetch **0.026 s = 319.7 MB/s** (10.3× the per-byte baseline), wind
**0.018 s = 471.5 MB/s** (15.3×). The guard is those two bodies in `AudioFetchTests`, and it is deliberately
**relative** — the fetcher must beat a per-byte loop over the same body by 3×, measured in the same run — because an
absolute wall clock is satisfied by a fast machine and says nothing about how the body was read.

**What this decision does not say.** Nothing about peak memory: the chunk stream buffers without bound and is
bounded in practice only by the consumer writing each chunk straight to disk, which is recorded in
`BodyChunks.swift`'s own header. Nothing about the 16-track freeze either — that is D3's, and this only makes its
window forgiving rather than load-bearing, as D3 said it would.

---

## D5 — 2026-12-27: a file's completeness is recorded beside it, and the player asks for it

**The question.** D3 made the prefetch a window and said in as many words that a tap cancels a download and that
"the partial file stays on disk as the resume input". Nothing said how anything would later tell that file from a
finished one. The owner's report — *"op seconde 30 ineens een andere song"*, and a seek that lands on another track —
asked what that gap costs.

**Measured before.** In this simulator's app store, **67 of 473 downloaded files (14 %) fail a decode check**
(`ffmpeg -v error -i <file> -f null -`: `invalid residual`, `Header missing`, `invalid new backstep`), and their sizes
stop at exact multiples of 256 KiB — `TrackFetcher`'s `flushAt`. `tr-6738` is **2 097 152 bytes** against a header
claiming **354.8 s**; a 1.8 MB FLAC holds about 20 s of audio. Every consumer asked `FileManager.default.fileExists`
(`AudioController.swift:758`, `:985`, `:1153`), so such a file was never resumed and never completed: it was scheduled
as if whole, the player played until the bytes stopped, `heardToItsEnd()` became true at the real end of the data, and
the boundary moved the queue on — the next track starting at whatever second the truncation fell on. MP3 is worse than
FLAC because a truncated FLAC usually trips `AVAudioFile`, which is why those looked like "skipped" instead.

**Decided: completeness is a fact the store records, not a question the network is asked.** A finished fetch writes
the server's whole-file byte count into a sidecar at `totals/<source>/<id>` (decimal ASCII), and a file is usable only
when its size on disk equals that number. `totals` is a reserved first component, so no track path
(`tracks/<source>/<id>`) can collide with a sidecar. `TrackFetcher` takes the total from `Content-Range`'s `/total` for
a `206` and from `Content-Length` for a `200`, compares what landed with it, and throws `truncated` when a
*well-formed* but short `206` lands (`bytes 0-999/5000` with 1 000 bytes sent used to pass silently); the partial file
stays as the resume input and gets no sidecar. A `200` clears the old sidecar **before** rewriting the file, so a crash
mid-write cannot leave a stale total beside a fresh file. `Store.usableFile` answers a file only when the pair agrees:
a **shorter** one — or one with no sidecar, i.e. downloaded before this change — is kept and nil is answered, so the
next fetch resumes from those bytes and a file that is already whole completes itself on the `416` path without
downloading a byte again; only a file **longer** than its recorded total is thrown away, because no range can repair
it. `DownloadManager` records the same fact when its download finishes, so an offline file is complete before it is
ever played.

**Measured after**, iPhone 17 simulator, the same loopback harness:

```
FETCH d5partial error=stream cut short: expected 20000 bytes, got 10000
FETCH d5partial onDisk=10000 cappedAt=10000 total=20000
FETCH d5finished onDisk=30000 totalBytes=30000
FETCH d5refetch second onDisk=25000 totalBytes=25000
FETCH d5whole onDisk=30000 totalBytes=30000
CONTROLLER d5 seeded half=24098 of 48196
CONTROLLER d5 onDiskAfterPlay=48196 full=48196
DOWNLOAD d5 recorded=Optional(100000) size=100000
CONTROLLER d5 autoplay seeded half=24098 of 48196
```

The last pair is the P0 itself: a half file seeded in the store is not scheduled — the server is asked, the fetch
finishes the file, and the output is handed 48 196 bytes, never the 24 098 that were there. The `DOWNLOAD` line is the
other writer: a finished offline download records its total too, so the same file is playable offline. The autoplay
line is the fourth reader: a pick whose file is half on the device joins neither the schedule nor the queue.

**What was tried and dropped.** A resume loop inside `fetch` — re-asking for `bytes=<onDisk>-` until the total is
reached — was considered and dropped: the real `/api/file` server answers the whole remainder in one response, so the
loop would restructure a two-hundred-line function for no behaviour gain, while the error already leaves the partial
file as the resume input and the next ask continues. `URLSession.download(for:)` stayed dropped for D4's reason (its
file appears only on completion). Trusting a file whose size happens to be plausible was never an option: the 67 files
are exactly that.

**What this decision does not say.** Nothing about the seek's identity when the file really is whole — that is the
remaining half of the owner's report and is decided after this fix is heard. Nothing about the page's More music
sheet (PB-17), the tape, or the four docs' counts. Nothing about a server that lies consistently: a `206` whose total
matches what it sent is indistinguishable from a finished file, and this decision trusts the server's number.

---

## D6 — 2026-12-27: a transfer that ends early is resumed, and the fetch says what it measured

**The question D5 left open.** D5 shipped with one deliberate omission, written into its own text: a `truncated`
answer was an error, and "a resume loop here was considered and dropped: the real `/api/file` server answers the whole
remainder in one response". That was a judgement about how often a transfer ends early, and it was made without a
measurement.

**The measurement that reversed it**, the same day, by the owner: eight files written **16:17–16:21 on a FRESH
download** (the app had been reinstalled since the earlier cleanup), every one of them truncated, and **not** at
flush-buffer multiples — `tr-2513` 2 826 496 bytes for a 303.2 s header, `tr-2596` 9 536 528 for 345.2 s, `tr-1386`
15 687 632 for 227.3 s (10.78×, 36.4× and 59.8× 256 KiB). So a cut-short transfer is the common case, not the rare
one. And `log show` over the same window (16:08–16:22, `process == "Cratarr"`) held **no line at all** about fetches,
lengths or truncation: the fetch path was silent, so a bug of this class had to be found by reading file sizes by hand.

**Decided.** Two things, and the second is why the first can be trusted:

- **A `truncated` answer is retried from what landed**, up to six times and never twice without progress. Every
  attempt after the first is a plain resume (`bytes=<onDisk>-`), so a path that cuts every answer short still finishes
  the file, and a pathological one stops instead of spinning. Without this, D5 turned "a track that broke mid-song"
  into "a track that will not start" — the wrong trade for the owner's own data.
- **Every fetch outcome writes one line to the unified log**, `[Cratarr fetch] <source>/<id> …`, naming the bytes on
  disk against the server's declared total: `whole`, `TRUNCATED`, `short stream`, `cancelled` (including a cancel
  that lands before the headers arrive, which is where a tap usually interrupts a download), `refused`
  (every early exit `fetchOnce` can take — a bad status, a `416` whose total does not match, a bad `Content-Range`,
  an undeclared length, a timeout or no route — logged once by `fetch`'s own catches, which is what makes the claim
  "every outcome" rather than "every outcome the happy path can reach"), and the `resuming`/`giving up after attempt
  N` lines the loop emits.

**Measured after**, iPhone 17 simulator, loopback server:

```
FETCH d5partial onDisk=20000 lastCallWrote=10000 total=20000
FETCH short onDisk=120000 lastCallWrote=0 total=120000
FETCH d5stall error=stream cut short: expected 20000 bytes, got 21
[Cratarr fetch] d5/p1 TRUNCATED onDisk=10000 total=20000 resumedFrom=0
[Cratarr fetch] d5/p1 resuming after attempt 1: onDisk=10000 total=20000
[Cratarr fetch] d5/p1 whole onDisk=20000 total=20000 resumedFrom=10000 ranged=true
[Cratarr fetch] fetchtest/g1 short stream got=120000 promised=140000 onDisk=120000 resumedFrom=0
[Cratarr fetch] fetchtest/g1 already whole (416) onDisk=120000 total=120000
[Cratarr fetch] d5/p2 TRUNCATED onDisk=3 total=20000 resumedFrom=0
[Cratarr fetch] d5/p2 resuming after attempt 1: onDisk=3 total=20000
… six attempts, three bytes each …
FETCH d5stall onDisk=21 total=20000
```

The first pair is the point: an answer capped at half is resumed and the whole 20 000 bytes land. The last is the
bound: a transfer that adds three bytes per attempt gives up at the retry limit with 21 bytes on disk — kept, not
handed out, and not called complete.

**What was tried and dropped.** Trusting the `416` path alone to settle a short file: it repairs a file that is
already whole, but a genuinely short one has nothing to repair it from, which is why the retry exists. Raising the
retry bound past six: each attempt costs one request, and a path that cannot deliver 20 KB in seven tries is not a
path that will deliver a 40 MB track either.

**What this decision does not say.** **Why** a fresh transfer ends early — that is now answerable from the log (the
`TRUNCATED`/`short stream` line names the byte at which it stopped, and the next run can read it off a device),
but this decision only makes the app survive it and measure it. Nothing about the seek's identity, the page's More
music sheet, or the tape.

---

## D7 — 2026-12-27: the queue sheet's tick is measured, and it costs the rows nothing

**The question D2 left open.** D2 measured the sheet's *opening* (18 / 28 / 53 ms at 5 / 25 / 51 rows, ~0.75 ms a
row) but not its **tick** — `count` (`QueueSheet.svelte:75`) and `lines` (`:258`) are rebuilt on every player
report — and it withheld the window and the memoised sums until the tick had a measured pair. The browser could not
show it then: the page's own player stopped at its first track.

**What made it measurable, without touching the app.** Two facts about the page, both already true:
`remote.svelte.ts:187` keeps its own position clock (`clock.tick`, every 16–200 ms while it plays), and every tick
re-runs `count` — so a window with the sheet open holds real ticks whether or not the audio keeps going; a 3 s
fixture track asks for the 16 ms floor, **60 ticks a second, sixty times the app's 1 Hz report**, which is a
stress rate rather than a flattering one. And `setRepeat('one')` keeps the player going past a 3 s track.

**Measured**: WebKit at 390×844 (the app's engine family, the owner's size), the repository's fixture library on a
throwaway server, the page's own `playQueue`, the queue sheet open, three runs at each size, each a 6 s window:

| rows drawn | page's own clock, 6 s | six identical reports (fresh objects, the app's shape) | frames p50 / p90 / worst |
|---|---|---|---|
| 4 | 0 mutations in the rows | 0 mutations | 17 / 19 / 51 ms |
| 50 | 6 child mutations, all one cover | 0 mutations | 17 / 19–21 / 75 ms |

The per-tick work, timed at its own list size: at 50 rows the sum over the coming durations **3.3 µs** and the
`toLocaleTimeString` **20–30 µs** (at 4 rows: 0–3.3 µs and 23–47 µs — the clock text is the only thing there that
changes) — at 60 ticks a second under 2 ms of a second, at the app's 1 Hz under 0.05 ms. Which half follows which
matters, and the source says so: `count` reads `pos` (`QueueSheet.svelte:75`), so the page's own clock re-runs it;
`lines` (`:258`) reads `np`, `drag`, `asked`, `mineWaiting` and `accepted` and **not** the position, so only a
report touches the rows — and a report with the same data mutates nothing. The six child mutations the clock window
sees are not row work: watched with their targets logged, they are **one row's cover** — the `img` is inserted,
removed when its load fails, and the stand-in returns. No row re-renders per tick, at either size. The single
longest frame is longer at 50 rows (72–77 ms against 49–51); p50 and p90 do not move, so it is one frame in six
seconds, not a per-tick cost.

**The probe is proved live, not assumed.** A report whose data *changes* — one coming track's name and length
replaced — makes 4 text and 4 attribute mutations in the rows, and the clock line moves; the identical report makes
none. Without that pair, "0 mutations" would also be what a broken probe looks like.

**Decided: nothing is cut.** D2's rule is that a window and memoised sums wait for a pair that moves, and this pair
does not. The window and the memoised sums are **not built**; the sheet keeps drawing every row, which is what a
person sees. `ios/PLAN.md`'s S10 is closed by this and leaves the plan; D2's two references to it stay as they were
written, because a decision is not rewritten.

**What was tried and dropped.** Typing into the sheet's search as a stand-in for a per-row re-evaluation (the
fixture words matched no rows); an `XCTClockMetric` UI body comparing a long queue with a short one (the simulator
can neither queue fifty tracks in reasonable time nor resolve a per-tick difference between two launches); letting
the page's own player tick past its first track without `setRepeat('one')` (it stops at 3 s).

**What this decision does not say.** Nothing about a report's cost *arriving* through the app's bridge — that is
the app's own. And nothing about the owner's freeze beyond excluding this: the sheet's per-tick work is **not** what
grows with the queue. What grows is the sheet's **opening** (D2's 0.75 ms a row), and what the earlier measurement
named as the freeze's cause is the prefetch (D3).

Scripts and the six raw runs: `~/.hermes/notes/cratarr/queue-cost/` (`tick.mjs`, `validate.mjs`,
`whatmutates.mjs`, `tick-runs.txt`).

---

## D8 — 2026-12-27: the P0's two numbers, measured on the live app rather than on a stub

**The question D3 left open.** D3's pair — a `pause` applied after 1 516 ms, then 5 ms — came from
`PlaybackWiringTests`: the real fetch path against a loopback server that held its answer 1 500 ms. That proves the
mechanism, and it is not the owner's report. His freeze was on his own server, with 27–39 MB files per track and a
queue his page had actually built. So the acceptance of the P0 ("a 16-track queue freezes the app") rested on a
stub, and no run had ever measured the app against the real page and real files.

**How it was measured.** The app built from `a13d2c49`, the `iPhone 17` simulator, the owner's own signed-in
session, the app's own store emptied first so nothing was served from cache, and the page's first card pressed —
its queue line reads **`1 of 200`**, so the tail is 199 tracks and not a lucky small one. A throwaway UITest
(added for the run, deleted before the commit; the product is untouched) pressed the page's own controls and
printed the clock; the tail was read out of the app's own `[Cratarr fetch]` lines (D6's logging), which is why no
number here is inferred from the harness.

| what | number |
|---|---|
| launch → page up / player bar / first sound | 7 s / 10 s / **13 s**, cold |
| tap `Pause` → the wave's own name reads "Track position, paused" | **1.57 s**, while the next track's download was in flight |
| the position while held | 6.0 s → 6.0 s over 4 s |
| files on disk after 200 s of playback, nothing pressed | **4** (the playing track and D3's three ahead), 124.7 MiB — 25.5 to 37.2 MiB each |
| the first four, cold | the first whole 8.0 s after the play; the next three **+3.7, +2.5, +2.9 s** apart, so 9.1 s from the first to the fourth |
| downloads after the fourth, for the rest of the run | **none** |

So the freeze's mechanism is gone in the shape D3 decided, and it is visible as a shape rather than a speed: a
200-track queue no longer *has* a fifteen-download tail, because the prefetch holds three ahead and refills at the
boundary.

**What the 1.57 s is, and what it is not.** It is not D3's figure and it does not replace it. D3 measured the op
*inside* the app — a `pause` applied after 1 516 ms before the fix and 5 ms after it, against a server that held its
answer for 1 500 ms. This one measures a finger's whole way round: the tap, the op, the app's report, the page's
redraw and this harness's own 0.1 s poll of the accessibility tree, so it can only be an upper bound. What it settles
is the owner's symptom and nothing finer: the answer now arrives in well under the time one track takes to download
(2.5–8.0 s here), where before it could not arrive until that download had finished — and with sixteen tracks it was
fifteen downloads away.

**One thing the live run proved that a stub cannot.** `cratarr/tr-2507` answered a short stream — 5 131 712 of
35 756 541 bytes — and the fetch resumed from what had landed and finished it (`whole onDisk=35756541
total=35756541 resumedFrom=5131712`). That is D6 working on a real truncated transfer, which is exactly the
failure the owner heard as "at second 30 suddenly another song".

**What this decision does not say.** Nothing about how any of it sounds — gaplessness, level at a join, loudness —
which stays the owner's ear in `ios/QA.md`, and nothing about a real phone's storage or radio. It also does not
re-open D3: the window stays three, because three is what this measured.
