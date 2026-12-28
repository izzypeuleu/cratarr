# iOS — the contract, kind by kind

What the iPhone app must answer, one row per message kind, so that "is the app finished?" is a count and not an
opinion. `ios/PLAN.md` holds what comes next and in what order; this file holds what the app does now.

**The surface is enumerated.** `protocol/app.json` describes every message that travels over `window.CratarrApp`:
46 type names, **60 kinds** (direction × type), and ten `op` values that are not kinds. A name that travels both
ways is two rows here, because it is two obligations.

| | declared | live (a sender exists) | where |
|---|---|---|---|
| kinds, page → app | 36 | 32 | this file, `→` rows |
| kinds, app → page | 24 | 23 | this file, `←` rows |
| `player` ops | — | 23 | `PB` below |
| kinds with a fixture | — | 55 | `protocol/fixtures/` |
| declarations with no sender in `web/src` | 5 | — | `address`, `open`, `settings`, `network`'s page half, `tape` — all named in `NA` |

**Marks.** A row carries exactly one:

- **`Done:`** and the test that proves it. The test must exist and pass: a `Done:` whose test is missing is a lie
  the check catches. A visible row names its UI test body too, in the same proof column,
  after a `UI:` prefix.
- **`Planned: S<n>`** — the sprint in `PLAN.md` that closes it. A `Planned:` naming a sprint that file does not
  list fails the same check.
- **`na`** — the page sends it, iOS has nothing to answer, and the reason is written down.
- **`parked`** — a whole feature the app does not have yet, with the reason and the decision it waits on.

**Visible or invisible.** Every kind is one or the other, and the check fails on a kind that appears in neither list
or in both, so a new kind cannot arrive unclassified. **Visible** means a person can see its effect without leaving
the screen they are on: a drawn value, a control's state, a sheet, a sound, a list. **Invisible** means the kind only
moves data between the page and the app's own stores — identity, cookies, kept bookkeeping, network probes,
sign-ins, cached lists — and no screen shows it.

| | kinds |
|---|---|
| **visible** | `app`, `battery`, `device`, `device-set`, `export-save`, `keyboard`, `page-prefs`, `player`, `ramp`, `share`, `sign-out`, `signed-out`, `snippet`, `target` |
| **invisible** | `account`, `account-downloads-remove`, `address`, `back`, `device-folders`, `device-index`, `device-library`, `device-library-changed`, `device-music`, `device-plays`, `download`, `download-remove`, `downloads`, `hello`, `index-again`, `index-look`, `kept`, `kept-set`, `kept-sync`, `kept-start-again`, `live`, `location`, `network`, `network-test`, `nobody`, `open`, `scrobblers`, `server-fetch`, `server-fetched`, `servers`, `settings`, `tape` |
| **invisible rows of a visible kind** | `KPT-12` — the app→page `export-save` state: the page has no handler for it (`protocol/README.md`, drift D3), so no screen reads it. `PB-9` (`play`) and `PB-10` (`pause`) — never sent from any control: the page's own senders are `toggle, next, previous, seek, jump, add, move, remove, queue, direction, wind, repeat, radio, autoplay, sleep, skip_favourites` (the `hand(...)` calls in `localPlayer.svelte.ts`), and the control a finger presses produces `toggle` (`:2446`). `PB-12` (`stop`) — sent only inside `stop()`, on an output handover (`localPlayer.svelte.ts:2624`). `PB-18` (`upcoming`) — sent only when the page replaces what is upcoming (`localPlayer.svelte.ts:2143`), an internal caller. `DEV-3` (`page-prefs`) — the page also writes its own `localStorage` (`prefs.svelte.ts:854`), so "the next launch opens the way you left it" happens whether or not the app took the preferences, and no screen tells the two apart. `PB-21` (`mode`), `PB-22` (`preview`) and `PB-23` (`preview-end`) — implemented and unit-proven, but never sent from a control: the page's own `mode`/`preview`/`preview-end` are not among its `hand(...)` calls, and the `snippet` it does send the app maps onto `preview`. `DEV-8` (`keyboard`) — implemented and unit-proven, but this simulator raises no software keyboard (its only keyboard frame is WebKit's own accessory bar), so the height it reports can never lift a sheet here. `ACC-3` (`sign-out`) and `ACC-4` (`signed-out`) — implemented and unit-proven, but a sign-out ends the shared test session every other area test needs (the owner's credentials, 2026-12-27). `DCK-1` and `DCK-2` (`snippet`'s two halves) — implemented and unit-proven, but the clip is a sound and every drawing the page gives it is `aria-hidden` (`SnippetStrip.svelte:52`, whose playhead reads `snippet.at` at `:36`, and `SnippetMark.svelte:11`), so no element carries either; and the entry that sends the play exists only for a track that is *not* playing (`TrackMenu.svelte:398`), inside a modal sheet — with that sheet up the player's own readouts leave the accessibility tree (measured 2026-12-27: after pressing `Play snippet from 0:59` neither `Play`/`Pause` nor `Track position` remained in it) — while closing the sheet is itself the let-go (`TrackMenu.svelte:405` returns `endSnippet`, so the snippet ends when the menu goes), so the hold the clip puts on the music has no window a test can read. `DCK-3` and `DCK-4` (`target`) — implemented and unit-proven, but the page sends `target` only from its own plumbing (`playOn.svelte.ts`: the page-start seed `onSeedTarget` at `:216`, `pointAt` at `:89`, and `fromApp`'s legacy `server` correction at `:97`), and in the app none of those fires from a control: `choosable()` (`playOn.svelte.ts:29`) filters the app's own player out, so no second player is listed, `moveTo` returns at once when `output === prefs.output` (`output.svelte.ts:259`) and "This device" is already the output, and `decouple()` returns at once when `drivenName() === null` (`playOn.svelte.ts:75`); the app answers `self` always (`Target.swift:18-20`), which is the page's own default, and nothing in `web/src` draws `appInfo.target`, so no element on any screen differs. `DCK-5` (`ramp`) — implemented and unit-proven, but the app emits a ramp only for the wind, and that ramp carries `effect: false` (`AudioController.swift:694`), which is exactly what keeps the play button's own name and its `aria-disabled` still (`remote.svelte.ts:268`, `:272`); the ramp's fill is never drawn for it at all (`NowPlaying.svelte:116` takes a ramp as an effect only, `port().ramps && ramping.effect`), and what the wind does show — the deck, and the position travelling — is the player's own report, proven by the wind's row. A row listed here is invisible whatever its kind says, which is how a kind that travels both ways keeps one direction dead without losing the other's screen. |

A visible row's mark is `Done: testA, testB` + `UI: testC` in the same proof column — a unit test does not prove a
row a person can see (three `Done:` rows shipped broken that way on 2026-12-26: no seek, no play/pause, one track
queued twice). A visible `Done:` with no `UI:` name fails the check exactly as a `Done:` naming a missing body does,
and an invisible row that claims a `UI:` name fails it too. A visible row with no UI test yet carries `Planned: S8`,
which is the honest mark: S8 is the sprint that makes the count provable. `PB-19` was that row until 2026-12-27: the
knob is drawn only while the deck shows and Tape winding is on (`TapeDeck.svelte:155`, `NowPlaying.svelte:673`), and
both are reached through the Tape sheet a long press on the player's Play/Pause opens — which is how
`DirectionAreaUITests` turns them on before it presses the knob.

**The check.** `web/tests/ios-spec.test.ts` (landing A) holds this file against `protocol/app.json` and the tree:
every live kind has a row here, every `Done:` names a test body the suite has, every `Planned:` names a sprint in
`PLAN.md`, and no row is unmarked. Every kind is on exactly one of the two classification lists, and a visible
`Done:` names a UI test body that exists in `ios/CratarrUITests`. The rows of *Not a message — still the app's* are
held to the same rule: exactly one mark each, a `Done:` naming a test body that `ios/CratarrTests` or
`ios/CratarrUITests` really has (that table has no visible/invisible list, so either suite's name is accepted), a
`Planned:` naming a sprint `PLAN.md` lists, and no id twice. The signal table in *Logged signals* below is held by
the same guard: every row carries exactly one mark, and a signature the logs still carry with an `open` row fails
the check. It lives in the page's runner, not in `ios/CratarrTests`, because the iOS
suite runs inside the app on a simulator and cannot read the repository — the reason `ios-docs.test.ts` gives for
the same choice.

**Why rows and not prose.** Every row is an obligation of the same shape ("answer this, with these fields"), and
a table is what makes the count checkable. Where a kind has a real rule or a known trap, the row says it in one
line and the trap is repeated under `Never:`.

Nothing here is invented: fields are `protocol/app.json`'s, the page-side citations are the senders and handlers
that exist in `web/src`, and evidence is a test body in `ios/CratarrTests`, plus a UI test body in
`ios/CratarrUITests` where a person can see the row.

---

## SYS — the port and the shell

| id | dir | kind | what the app must do | proof |
|---|---|---|---|---|
| SYS-1 | → | `hello` | Send the `app` message to the page and start answering: the port is installed for the server's own origin only, a foreign origin gets nothing, a reply posted before the page assigned `onmessage` is buffered, not dropped, and the reports the app makes on its own clock are held until the page can take them. | `Done: testRoundTripRepliesWithAppMessage, testOriginGate, testReplyIsBufferedUntilOnmessageIsAssigned, testAHeldReportReallyReachesThePage` |
| SYS-2 | ← | `app` | Report what this app is: `player`, `mode`, `version`, and the device facts the page draws its Settings from (`levelling`, `outputs`, `inUse`, `preferred`, …). Four fields today — `batteryAllowed`, `deviceMusic`, `downloadQuality`, `stayReady` — are the `DEV` rows' job. | `Done: testAppMessageHasEveryGuardedFieldWithItsType` `UI: testTheAppSaysWhatItIsOnItsAboutSheet` |

---

## PB — playback

The page's player calls (`{type:'player', op:…}`, camelCase) are the app's own player's commands; what the player
does goes back as a `player` report. All twenty-three ops are answered, and each one's proof stands in its row;
the reports are the page's whole clock, so a report that stops or lies breaks the page's UI, not just its play button.

| id | dir | op / kind | what the app must do | proof |
|---|---|---|---|---|
| PB-1 | → | `queue` | Replace the queue, start at `index`, `play: false` loads it held | `Done: testQueueReplacesTheQueueAndStartsAtTheIndexGiven` `UI: testPlayingTheSameRecordAgainLeavesTheSameQueue` |
| PB-2 | → | `add` | Append (`index` places it, `now` plays the first added) | `Done: testAddAppendsAtTheEndByDefaultAndLeavesThePlayAlone` `UI: testAddingATrackToTheQueueAppendsItAndThePlayGoesOn` |
| PB-3 | → | `move` | Move an item, the playing item still playing | `Done: testMoveMovesTheItemAndKeepsThePlayingItemPlaying, testMoveAcrossThePlayingItemShiftsItsIndex, testMoveOutOfReachOrOntoItselfChangesNothing` `UI: testPlayNextInTheQueueMovesTheTrackUpAndThePlayGoesOn` |
| PB-4 | → | `remove` | Remove by `index`; the playing item gone, whatever is now at that place starts | `Done: testRemoveOfAPrecedingTrackShiftsTheIndexBack, testRemoveOfThePlayingTrackStartsTheTrackNowAtThatPlace, testRemoveOfAComingTrackLeavesThePlayAlone, testRemoveOfTheLastPlayingTrackLandsOnTheNewLast, testRemoveOfEverythingEndsThePlay, testRemoveOutOfRangeChangesNothing` `UI: testSwipingAComingTrackAwayTakesItOutOfTheQueue` |
| PB-5 | → | `jump` | Go to the track at its start | `Done: testJumpGoesToTheTrackAtItsStartPlaying, testJumpOutOfRangeChangesNothing` `UI: testTappingAComingTrackPlaysThatTrackFromItsStart` |
| PB-6 | → | `next` | The track after, at its start; at the end, nothing moves | `Done: testNextGoesToTheTrackAfterAtItsStart, testNextAtTheEndOfTheQueueDoesNotMove` `UI: testNextMovesOnAndStartsTheTrackItReaches` |
| PB-7 | → | `previous` | Three seconds in or less, the track before; past three, the same track again from its start | `Done: testPreviousPastTheRestartThresholdRestartsTheCurrentTrack, testPreviousNearTheStartOfTheTrackGoesToTheTrackBefore, testPreviousOnTheFirstTrackAlwaysRestartsIt, testPreviousAtExactlyTheRestartThresholdStepsBack` `UI: testPreviousPastTheThresholdRestartsTheTrack, testPreviousWithinThreeSecondsGoesToTheTrackBefore` |
| PB-8 | → | `seek` | Move the audio, not only the report | `Done: testSeekActsOnTheAudioNotOnlyTheReport, testAFlushedSegmentIsNotHeardAndARealEndIs, testABoundaryTheOutputDidNotHearLeavesTheQueueWhereItIs` `UI: testTappingTheWaveMovesThePlay` |
| PB-9 | → | `play` | Resume from where it was held | `Done: testPlayResumes` |
| PB-10 | → | `pause` | Hold the place the sound stopped at — the output is held, not stopped | `Done: testPauseHoldsWhereItIs, testPauseHoldsTheOutputInsteadOfStoppingIt` |
| PB-11 | → | `toggle` | Flip either way | `Done: testToggleFlipsEitherWay` `UI: testTheOpenPlayerPlaysHoldsAndPlaysAgain` |
| PB-12 | → | `stop` | Clear the queue, end the play, say so | `Done: testStopClearsTheQueueAndEndsThePlay` |
| PB-13 | → | `repeat` | Repeat off / one / all, decided by the crate | `Done: testRepeatSetsTheModeAndRepeatAllTurnsAutoplayOff, testTheCrateAnswersTheNextRoundOfRepeatAll` `UI: testTheQueueMenuCyclesRepeatAndMoreMusicSaysWhatItChose` |
| PB-14 | → | `radio` | Radio on, with its count and `radioBy` | `Done: testRadioStoresOnByAndCountAndTurningOffDropsItsInsertsAhead, testTheCrateAnswersWhereRadiosInsertsGo` `UI: testTheQueueMenuCyclesRepeatAndMoreMusicSaysWhatItChose` |
| PB-15 | → | `autoplay` | What plays after the queue ends | `Done: testAutoplayStoresItsSettingAndStopClearsItAndRepeatAllTurnsItOff, testTheCrateAnswersWhenAutoplayAsksAndHowMuch` `UI: testTheQueueMenuCyclesRepeatAndMoreMusicSaysWhatItChose` |
| PB-16 | → | `sleep` | The sleep timer: stop after this long | `Done: testSleepSetsTheTimerAndClearsItAndFiresByTheInjectedClock` `UI: testTheSleepTimerIsSetAndTheMoonSaysHowLong` |
| PB-17 | → | `skip_favourites` | Skip what the owner marked, as the crate says | `Done: testSkipFavouritesSetsTheFlagAndDropsBothLanesAhead` `UI: testTheMoreMusicSheetTogglesIgnoreFavourites` |
| PB-18 | → | `upcoming` | The next tracks the page asks for | `Done: testUpcomingReplacesEverythingAfterThePlayingTrackByTheCrateSplit, testTheCrateAnswersWhereTheUpcomingTracksStart` |
| PB-19 | → | `direction` | The tape's direction | `Done: testDirectionStoresTheKnobAndRefusesWhereNothingCanBeWound, testCanWindFollowsAWindablePlayingItem` `UI: testTheKnobTurnsBackwardsAndTheAppKeepsItThere` |
| PB-20 | → | `wind` | Wind the tape: `dir`, `ms`, `full` | `Done: testWindModelsTheHoldAndPhaseStopEndsIt, testAWindWithAnUnknownDirectionIsIgnoredNotCoerced, testAWindAdvancesThePositionFasterThanWallTime` `UI: testAHoldOnNextTravelsFurtherThanTheWallTimeAndPreviousTravelsBackwards` |
| PB-21 | → | `mode` | The player's mode (`cratarr`, `device`, `server:<id>`) | `Done: testModeStoresCratarrAndServerAndRefusesDevice` |
| PB-22 | → | `preview` | Play a preview stretch | `Done: testAPreviewPlaysItsClipOnTheEngineAndItsEndStopsIt` |
| PB-23 | → | `preview-end` | End it and duck out | `Done: testPreviewHoldsTheOutputAndPreviewEndLetsItGo` |
| PB-24 | ← | `player` | Report on change and once a second: `index`, `positionMs`, `durationMs`, `paused`, `notStarted`, `endOfTrack`, `error`, `queue`, the tape's fields. Every key must be in `protocol/app.json`'s list for `player`. | `Done: testVisibleEmitsOncePerSecondNoMore, testEveryReportedKeyIsInTheSpec` `UI: testTheOpenPlayerPlaysHoldsAndPlaysAgain` |
| PB-25 | → | `player` | The kind itself: one message, `op` choosing which of the twenty-three obligations above it is. Its row is here so the count is a count of kinds, not of ops. | `Done: testModelRoutesPlayerMessagesAndActivatesTheSessionOnce` `UI: testTheOpenPlayerPlaysHoldsAndPlaysAgain` |

**Never:** a report that advances while the state is paused, or a position taken from the queue's own clock
instead of the playing item's (the bug #64 fixed: every track after the first sat at its end).

`PB-7` is proven by a finger on both halves, and its rule was measured end to end before that. On 2026-12-26, in the
simulator against a real server, the app's own log carried the press all the way through — the play held at 0 ms on the
track after the first, then:

    op=next     idx=0 queue=200 paused=1 posMs=6107
    op=previous idx=1 queue=200 paused=1 posMs=0
    tick pos=0  idx=0 paused=1

`PlayerOps.previous` read `positionMs = 0` and moved the index back from 1 to 0, so page → bridge → state answered the
rule. What read as "Previous does nothing" was the harness: resolving a control in this web view costs ~1.1 s and one
interaction ~2–3 s, so a press aimed at a running track's first second landed at 4 539 ms — past the three-second
threshold, where restarting the same track is the correct answer — and the page was seen to lag a change by up to two
seconds, so a restart looked like nothing at all.

So the three-second window is **made, not timed**: `testPreviousWithinThreeSecondsGoesToTheTrackBefore` holds the play,
moves on while held — `next` on a held queue lands the track after at 0:00 and stays held — and presses Previous, so the
position the app reads is 0 whatever the tap latency is. The bar's name is the proof: it says the first track again.
Both halves now carry a `CratarrUITests` body, and the bodies wait for the page's clock instead of sleeping a fixed
time: the scheme's four parallel clones made a four-second sleep read exactly 3.0 s once in three runs, which is a false
red on a busy host, not a wrong answer by the app.

---

## KPT — what this device keeps

The page's Downloads tab asks on open and after every change ( `Downloads.svelte:22-27`), and draws "This device"
from the answer. Today it asks and hears nothing, so the list is empty forever.

| id | dir | kind | what the app must do | proof |
|---|---|---|---|---|
| KPT-1 | → | `downloads` | Answer the tracks kept and their bytes (`askDownloads`, `web/src/lib/app.svelte.ts:177`) | `Done: testDownloadsAskIsAnsweredOnThePage` |
| KPT-2 | → | `kept` | Answer the lists and how each stands: `accounts`, `budget`, `current`, `items`, `running`, `unreadable`, `used`, `waiting` (`kept.svelte.ts:89`) | `Done: testKeptAnswerCarriesAllEightFields` |
| KPT-3 | → | `kept-set` | Keep or drop one item: `kind`, `source`, `id`, `name`, `on` (`kept.svelte.ts:78`) | `Done: testKeptSetKeepsAndDropsAttributedToTheSessionIdentity` |
| KPT-4 | → | `kept-sync` | Sync now, the schedule's rules (Wi-Fi, charging) still holding (`kept.svelte.ts:102`) | `Done: testKeptSyncWaitsOnTheRulesAndRunsWhenTheyAllow` |
| KPT-5 | → | `kept-start-again` | A list that could not be read, read again (`kept.svelte.ts:83`) | `Done: testAnUnreadableListSaysSoAndStartAgainReadsItAgain` |
| KPT-6 | → | `download` | Download these tracks now (`app.svelte.ts:170`) | `Done: testEnqueueAttributesTheSessionIdentityAndTheTrackFacts` |
| KPT-7 | → | `download-remove` | Remove these ids, or `all` (`app.svelte.ts:179`) | `Done: testDownloadRemoveAllIsAppliedAndReported` |
| KPT-8 | → | `account-downloads-remove` | Remove one account's kept things (asked at sign-out) | `Done: testRemovingAnAccountTakesOnlyItsJobsAndFiles` |
| KPT-9 | ← | `downloads` | The tracks kept, their bytes, and whose (`who`) | `Done: testDoneJobReportsItsTrackFactsAndState` |
| KPT-10 | ← | `kept` | The same lists, reported after a change | `Done: testAKeptReportFollowsEveryChange` |
| KPT-11 | → | `export-save` | Save an export to Files: `token`, `name` (`app.svelte.ts:173`) | `Done: testAnExportSaveHandsTheNamedFileToThePickerAndSaysSo, testAnExportSaveRefusesNamesThatLeaveTheTempDirectory` `UI: testTheExportSavesThroughTheFilesPicker` |
| KPT-12 | ← | `export-save` | How the save stands: `token`, `state`, `error`. The page has no handler for it (`protocol/README.md`, drift D3): the app emits it, nothing on the page reads it. | `Done: testAnExportSaveWithoutTokenOrNameAnswersFailed, testAnExportSaveHandsTheNamedFileToThePickerAndSaysSo` |

**Never:** a kept list that reports `syncing` while nothing runs, or a budget refusal with no reason the page can
show (`kept.svelte.ts` says an unreadable list "takes nothing until it starts again").

---

## DEV — the app's Settings and the page's

The page renders its "This device" Settings from the `app` message and sends every change back as `device-set`.
With nothing answered, the page shows its own defaults — `syncBudgetGb: 20`, `mobileData`, `addresses: false` —
as facts about a phone that may not even have 20 GB to spare.

| id | dir | kind | what the app must do | proof |
|---|---|---|---|---|
| DEV-1 | → | `device` | Answer every device fact the page asks for (`app.svelte.ts:185`) | `Done: testDeviceAnswersEveryAppFieldThePageTypeGuards` `UI: testTheDevicePartShowsWhatTheAppSays` |
| DEV-2 | → | `device-set` | Apply a change and then report it in `app`: `player`, `downloadQuality`, `mobileData`, `syncBudgetGb`, `syncOnlyCharging`, `levelling`, `levelUnknown`, `output`, `ordered`, `order`, `startStop`, `stayReady`, `preferLocal`, `public`, `local`, `server`, `forget` | `Done: testDeviceSetAppliesTheScalarPrefs, testPlayerComesFromThePrefWithTheDeviceNameAsFallback, testMobileDataIsAppliedToTheKeptRules, testSyncBudgetGbSetsTheKeptBudgetInBytesAndZeroLiftsIt, testSyncOnlyChargingRequiresCharging, testServerIsTheLegacyAliasForPublicAndEmptyLocalClears, testStartStopIsEchoedAsTheStoredObject` `UI: testStayReadyTurnsOnAndTheDeviceRowSaysSo` |
| DEV-3 | → | `page-prefs` | Take the page's own preferences so the next launch opens the way the owner left it (`prefs.svelte.ts:860`) | `Done: testPagePrefsPersistsTheDevicePrefsTheOwnPrefsAndTheirOwner, testTheRestoreScriptWritesTheStoredPrefsIntoLocalStorageBeforeThePageRuns` |
| DEV-4 | ← | `network` | Tell the page when the connection changes: `kind`, `online`, `validated` | `Done: testAWifiPathReportsWifiOnlineAndValidated, testAnUnsatisfiedPathReportsNoneAndOffline, testACellularPathReportsCellular, testAWiredPathReportsEthernet, testAnUnmappedInterfaceReportsOther` |
| DEV-5 | → | `network-test` | Ask the app to reach each address it knows | `Done: testAnUnsetAddressAnswersNull, testAPublicProbeAnswered401AnswersSignedOut, testReachableAddressesAnswerTrueWithNoSignOut, testUnreachableAddressesAnswerFalse, testTheNetworkTestAnswerReachesThePageOnItsWebView` |
| DEV-6 | ← | `network-test` | Answer per address: `local`, `public`, `signedOut` | `Done: testAnUnsetAddressAnswersNull, testAPublicProbeAnswered401AnswersSignedOut, testReachableAddressesAnswerTrueWithNoSignOut, testUnreachableAddressesAnswerFalse, testTheNetworkTestAnswerReachesThePageOnItsWebView` |
| DEV-7 | → | `battery` | "Allow background listening" (`app.svelte.ts:181`). iOS has no equivalent: answer `batteryAllowed: false` and say so in the page's own words | `Done: testBatteryAnswersNothingAndDoesNotCrash` `UI: testTheBackgroundRowSaysIosMayStopItAndItsSwitchStaysOff` |
| DEV-8 | ← | `keyboard` | The on-screen keyboard's height, so the page's bottom glass sits above it (`keyboard.svelte.ts:1-20`) | `Done: testTheKeyboardHeightIsTheWindowGapAboveItsFrame, testADismissedKeyboardAtTheWindowBottomAddsNoHeight` |
| DEV-9 | → | `share` | Share `title` and `text` through the system sheet (`share.ts:10`) | `Done: testShareHandsTheTitleAndTextToThePresenter, testShareWithoutAWebViewPresentsNothing` `UI: testTheShareMenuOpensTheSystemSheet` |

**Never:** a setting the page can change that the app silently ignores. `device-set.mobileData` is the live
example: the page sends `all|none|notDownloads` and Android reads a boolean named differently, so the control
never reached either side (`protocol/README.md`, drift D5). On iOS it either works or the row does not exist.

---

## ACC — whose this device is

| id | dir | kind | what the app must do | proof |
|---|---|---|---|---|
| ACC-1 | → | `account` | Learn the signed-in account's name and key the kept things by it (`me.svelte.ts:29`, decision 0101) | `Done: testAccountKindStoresAnAuthoritativeNameWithoutReading, testAccountEmptyNameBecomesNobody` |
| ACC-2 | → | `nobody` | Nothing learnt on this device: nobody's (`app.svelte.ts:198`) | `Done: testNobodyKindMakesNobodyAndLeavesTheJobs` |
| ACC-3 | → | `sign-out` | End this address's session for the app's own requests, and, with `remove: true`, the account's kept downloads | `Done: testSignOutWithRemoveTakesTheAccountKeptJobsOnly` |
| ACC-4 | ← | `signed-out` | Say it is done. The page waits `within(done, 20_000)` for this (`signOut.svelte.ts:34`) — unanswered, every sign-out takes twenty seconds | `Done: testSignOutAnswersSignedOutOnThePage` |

**Never:** a sign-out that leaves the app's own requests signed in (the cookie jar is the app's, #61), or one the
page has to time out.

---

## SRV — more than one Cratarr

**One server — the owner's decision, 2026-12-26.** This app talks to one Cratarr, so these four kinds have nothing
to answer. The page may still send them and the page's own list still works; the app is simply not the second
library's keeper. A second server would need a decision first (one app, two libraries, two kept stores), so the
rows are `na` rather than parked.

| id | dir | kind | what the app must do | proof |
|---|---|---|---|---|
| SRV-1 | → | `servers` | One server: there is no second address to hold, so `list`, `keep` and `forget` have nothing to act on. | `na` |
| SRV-2 | ← | `servers` | The same, back: with one server there is no list to report. | `na` |
| SRV-3 | → | `server-fetch` | One server: the app's own requests already carry its sign-in (ACC-1), and a fetch made *for* the page on another server's session does not exist. | `na` |
| SRV-4 | ← | `server-fetched` | The same, back. | `na` |

---

## IDX — the index away from home

| id | dir | kind | what the app must do | proof |
|---|---|---|---|---|
| IDX-1 | → | `index-look` | Search the index kept on the device (`told` = what to look for) | `Done: testALookAsksForWhatMovedAndEmitsTheDeviceIndex` |
| IDX-2 | → | `index-again` | Build or refresh it | `Done: testAnIndexAgainTriesWhatStoppedAndEmits` |
| IDX-3 | ← | `device-index` | The index's `at`, `covers`, `metered`, `parts`, `rev` | `Done: testTheDeviceIndexReportCarriesThePartsAndTheKeptRevs` |

**Never:** an index that answers a stale `rev` as if it were current.

---

## DCK — the deck, the clips, the tape

| id | dir | kind | what the app must do | proof |
|---|---|---|---|---|
| DCK-1 | → | `snippet` | Play a stretch (`play: {source, id, from, from_ms, to_ms, fade_ms, duck}`), or `stop` | `Done: testASnippetPlayBecomesThePreviewStretchAndStopEndsIt` |
| DCK-2 | ← | `snippet` | Where the clip's playhead is (`at_ms`) | `Done: testTheClipPlayheadIsReportedAsAtMsAndNullAtItsEnd` |
| DCK-3 | → | `target` | Which output or player the page points at (`to`) | `Done: testTargetAnswersItsOwnOutputAndSaysWhy, testTheTargetAnswersSelfWithThePagesOwnAsk` |
| DCK-4 | ← | `target` | What the app's own choice is (`target`, `why`) | `Done: testTargetAnswersItsOwnOutputAndSaysWhy, testTheTargetAnswersSelfWithThePagesOwnAsk` |
| DCK-5 | ← | `ramp` | A speed ramp the page draws: `dir`, `effect`, `from`, `full`, `ms` | `Done: testAWindStartEmitsTheRampAndItsLetGoEmitsTheNullDirEnd` |
| DCK-6 | ← | `tape` | **Dead:** the page registers a handler, no sender exists in `android/` or `web/src`; the tape's state arrives inside `player` reports (`protocol/README.md`, drift D2) | `na` |

---

## LOC — the place and the listening tail

| id | dir | kind | what the app must do | proof |
|---|---|---|---|---|
| LOC-1 | → | `location` | The page's "moment here": is this place known, and may it be asked. A plain ask answers the place or nothing; only `op: ask` prompts for permission | `Done: testAPlainAskWithAPlaceAnswersLatAndLonOnThePage, testTheOwnersTapAsksForPermissionThenAnswers, testARefusedPermissionAnswersNoNumbersAndAsksNothingAgain, testTheLocationKindHasALiveHandlerAndAnswersThroughIt` |
| LOC-2 | ← | `location` | `lat`, `lon` — and the bare message when there is no place, never a number that is not one (`momentHere.svelte.ts:39-42`) | `Done: testAPlainAskWithAPlaceAnswersLatAndLonOnThePage, testAPlainAskWithNoPlaceAnswersTheMessageWithoutNumbers` |
| LOC-3 | → | `device-plays` | The plays made on this device (`localHome.svelte.ts:26`); the store's writer is the parked local-mode lane, which says so | `Done: testAnEmptyStoreAnswersAnEmptyArrayAndTheKindIsLive, testARecordedPlayIsReportedWithIdAtAndCount` |
| LOC-4 | ← | `device-plays` | `plays`, as the page's own list: one entry per track id, when last played and how often, latest first, 200 at most (Android's `PLAYED_HERE_MOST`), each account's apart | `Done: testARecordedPlayIsReportedWithIdAtAndCount, testTheSameIdTwiceKeepsOneEntryWithCountTwoAtTheFront, testTheListCapsAtTwoHundred, testAnotherAccountsPlaysAreNotThisAccounts, testAnUnreadableDocumentAnswersEmpty` |
| LOC-5 | → | `scrobblers` | `op: list`, `keep`, `forget`, `lastfm`, `way` — what this device scrobbles with: the sign-ins kept in the Keychain per account (decisions 0091, 0101), Last.fm signed in through its own page and its token traded for a session | `Done: testKeepStoresTheListenBrainzTokenInTheSecretStoreAndReportsItsName, testForgetRemovesAServiceAndTheReportSaysNullAgain, testWayStoresDeviceServerAndTrackingAndTurningTrackingOffDropsTheQueue, testTheLastfmOpKeepsThePendingKeySecretAndACompletingSignInStoresTheSessionAndReportsTheName, testUnknownOrMissingOpAnswersTheReportAndChangesNothing` |
| LOC-6 | ← | `scrobblers` | `here` (each service's name, and why it stopped) and `queued`, reported after every op — a submit that is refused for a sign-out marks that service broken in the service's own words | `Done: testListAnswersHereNullsAndQueuedZeroAndTheKindIsLive, testTheQueueCapsAtFiveThousandAndCountsWhatWaits, testAFlushSendsOneQueuedPlayOnceAndForgetsIt, testARefusedListenBrainzSubmitMarksTheSignInBrokenWithTheServicesMessageAndKeepsNothingLost, testSignatureMatchesTheQuotedVector` |

---

## Parked — a whole feature the app does not have

| id | dir | kind | why it waits | mark |
|---|---|---|---|---|
| PARK-1 | → | `device-music` | Local mode: the phone's own files. A scanner, a folder picker and a permission engine of its own; the page gates the whole surface behind `deviceMusic: 'granted'`, which this app never says. Waiting on a decision, not on effort. | `parked` |
| PARK-2 | ← | `device-library` | Local mode's answer: what the phone holds. | `parked` |
| PARK-3 | ← | `device-library-changed` | Local mode's change notice. | `parked` |
| PARK-4 | ← | `device-folders` | Local mode's folder picker (`op: folder`, `folders`). | `parked` |
| PARK-5 | → | `live` | Live sound / the visuals' own audio path. Not in a sprint until the visuals are in scope on iOS. | `parked` |
| PARK-6 | ← | `live` | The same, back: the meter and the ticks the page draws. | `parked` |

---

## Not applicable — answered with nothing, on purpose

| id | dir | kind | why | mark |
|---|---|---|---|---|
| NA-1 | → | `back` | Android's hardware back. iOS has no such button, and the page's own navigation does not need one; a swipe is Safari's, not the page's. | `na` |
| NA-2 | ← | `back` | The same, back: the page's answer to a back it will never be sent. | `na` |
| NA-3 | → | `address` | A dead path: Android handles it, `web/src` contains no sender (`protocol/README.md`, drift D1). | `na` |
| NA-4 | → | `open` | No sender in `web/src` today; documented in `protocol/app.json`'s `needs-review`. The page's own link sheet opens an off-site link with `window.open(url, '_blank')` (`web/src/lib/LinkSheet.svelte:22`), its `also` entries repeat the call (`:35`), and a web view with no `WKUIDelegate` drops both — so every off-site link in the app does nothing today. It is a page bug first (the page should send `open`; its only `type: 'open'` is a Worker message, `tape/tape.svelte.ts:109`), and this row records it rather than marking the app's answer `na` in silence. | `na` |
| NA-5 | → | `settings` | No sender in `web/src` today; same list. | `na` |

`network`'s page → app half belongs here too: the page never sends it, only receives it (its `←` row, `DEV-4`),
so its declaration is one of the five without a fixture. It has no row of its own because it is not a live kind.

---

## Not a message — still the app's

Some of what the app owes never travels over `window.CratarrApp`: the system surfaces it publishes to, the page it
loads, the string it announces itself with. `protocol/app.json` cannot list them, so no row above can hold them — and
an obligation with no row is one no plan can see, which is how six of them went unrecorded until 2026-12-27. Each row
names the mark it carries and where it is measured. A row may not stay silent.

| id | what the app owes | why it waits | mark |
|---|---|---|---|
| NM-1 | The Now Playing tile — the lock screen's and Control Centre's view of what plays. It is published through `MPNowPlayingInfoCenter` (`NowPlaying.swift:113`) only when something changes, which `testFiveTicksThatOnlyMoveThePositionDoNotRepublishTheTile` and `testAPauseASeekAndANewItemEachPublishTheTile` prove. | What a lock screen *draws* is `ios/QA.md` row 7, which needs the owner's phone: this simulator has no lock screen. | `parked` |
| NM-2 | The car: the buttons a head unit sends, through `MPRemoteCommandCenter` (`NowPlaying.swift:250`), each forwarded as the page's own message (`testTransportButtonsSendThePagesOwnMessages`) — and CarPlay. | The remote commands exist; `ios/QA.md` row 9 needs a device. CarPlay itself is a decision of its own, not planned (`ios/PLAN.md`, Parked). | `parked` |
| NM-3 | Push, so "Play On" reaches a closed app — Android wakes through UnifiedPush (`docs/plans.md:558`). | Nothing on iOS: `ios/Cratarr` registers for no remote notification. A free personal team has no push, so it needs a paid account and a decision. | `parked` |
| NM-4 | The bundled page, so a cold start with no network still opens an app (decision 0085, "not built"). | `CratarrApp.swift:23` hands `WebShell` the server's address and `WebShell` loads the server's own page: no network means no app. | `parked` |
| NM-5 | The UA the page's Diagnostics names: `CratarrApp/<version>`. | Set on the web view (`WebShell.swift:23`, `:32`) and read back into the app's log (`:109`), but no test proves it arrives, and the page's Diagnostics is a signed-in screen. | `parked` |
| NM-6 | The loopback server that serves the kept index to the page (`/__device/*`). | Decided (`ios/DECISIONS.md` D1) and not built: off the Order's critical path, built after it from D1's own shape. | `parked` |
| NM-7 | `GaplessQueuePlayer`'s state is the second class of audio state: `currentPositionMs` (`GaplessQueuePlayer.swift:83-89`) reads `queue`, `currentIndex` and `segmentStartFrame` on the main thread — `PlaybackModel.tick()` on `RunLoop.main` — while `AudioController`'s turns mutate all three on the cooperative pool. Same class as `#147`'s cache, one layer down; found by `#147`'s review. | Fixed: `GaplessQueuePlayer`'s own state is now guarded by one `NSLock` (`NSLock.withLock`) — nothing that holds it calls the node — and every mutating entry point is serialized by `AudioController`'s turnstile, so the lock protects the main-thread reader. Proved red→green under Thread Sanitizer in `#149` (`ae180c26`) with `testTheRealPlayerAnswersItsPositionWhileTheScheduleMovesUnderIt`. | `Done: testTheRealPlayerAnswersItsPositionWhileTheScheduleMovesUnderIt` |

---

## Logged signals

A logged signal is a defect with a home. Everything the app says while it runs — a JavaScript type error in the
page, an audio queue missing its deadline, the process being killed — appears only in the log, so a suite can be
green over an app that is broken in exactly the ways a person notices. The signatures are `ios/signal_classes.json`,
moved from the scan note so the repo holds the one copy; `ios/signal-to-row.py` files one row per signature the
moment a UI log carries it. `uitest.sh` runs the tool's `--check` after every suite, and a signal whose row says
`open` fails the check — a row closed `fixed in <sha>` is green for the log that found it and red again the moment a
later log carries the same signature — so filing is not silencing. A row is closed by naming the commit that
fixed it, or by naming, with the measurement, why it is noise. A signature that is a *class* — `page-error` matches every `[Cratarr page] error:` line — cannot be closed by a row: rows are keyed by signature, so one `noise` mark would silence every page error for good. A page message measured to be noise is therefore excluded where its own sentence can be named, in `ios/signal_classes.json`'s noise list, and its `why` carries the measurement; anything else the page reports is unfiled and red. The app's own unified-log stream is read
too: `check.sh` captures `process == "Cratarr"` for each suite's own window and a signal there needs a row
exactly as a uitest log does.

| id | signature | the line the log carried | log | filed | mark |
|---|---|---|---|---|---|

---

## The tally

```
page → app   36 declared, 32 live:   done 27 · planned 0 · parked 2 · na 3
app → page   24 declared, 23 live:   done 16 · planned 0 · parked 4 · na 3
player ops   23:                     done 23 · planned 0
```

Counted from this file's own rows: 32 = 27 done + 0 planned + 2 parked + 3 na, and 23 = 16 + 0 + 4 + 3. The check holds them to
`protocol/app.json`; if the page gains a kind, a row is missing and it says so.

`Done` on this file does not mean "works on a phone": `ios/QA.md` holds the checks only ears and a device can
make, and an unsigned row there is a check nobody made.
