# Spike measurements — iOS

Each numbered phase of `ROADMAP.md` has a measurement whose answer decides an architecture.
This file records what was measured, how, and the verdict. A measurement here is a command and
a number, never an impression.

Every `xcodebuild` and `simctl` call needs the Xcode developer directory, because `xcode-select`
is left on Command Line Tools for `git`:

```sh
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
```

---

## P0.6 — Gapless across a track boundary

**Question.** Does AVFoundation, played through `AVQueuePlayer`, deliver a gapless join between
two files? One number per format decides it: how many samples of silence a join gains.

**Answer.**

| format | albums | samples of silence at the join | in milliseconds |
|---|---|---|---|
| FLAC | 3 real + 3 exact-truth | **0** — every file, every run | 0.0 |
| MP3 (LAME gapless header) | 3 real | **529 / 529 / 529** in 4 of 5 runs; 529 / 0 / 529 in the fifth | **12.0 / 12.0 / 12.0**, worst run 24.0 |
| MP3 | every track of 5 albums, 23 files | 0, 156 or 529 extra samples per file; **10–13 of 23 affected per run**, 3 of 23 differ between runs | **0.0 – 12.0** per file |
| MP3 | 3 exact-truth synthetic | **0** | 0.0 |

The extra samples are silence: where a file's decoder output runs past its declared length, the
RMS of exactly those samples is **−180 dBFS** (i.e. below one 16-bit step, all zeros) while the
music immediately before them sits at **−70 to −93 dBFS**.

**Verdict: `AVAudioEngine` + own decoder.** FLAC is gapless through AVFoundation; MP3 is not, and
not even consistently so — the same file decodes 0, 156 or 529 samples past its declared length
depending on the run. A join therefore gains 0–24 ms of silence that cannot be predicted from the
file's headers, so it cannot be compensated for ahead of time either. `AVQueuePlayer` has no way
to trim a file to an exact sample count, so this is not a bug that can be worked around inside the
player: the app has to drive decoding itself and count samples.

### How it was measured

`ios/Probe/` is a test target, not a screen. It decodes files with `AVAssetReader` — the same
CoreAudio decoder AVPlayer uses — and compares the frames it emits with the length the container
declares:

- **MP3**: `frames × 1152 − encoder delay − encoder padding`, from the Xing/Info + LAME tag. The
  reader in `Probe/ContainerLength.swift` parses that header itself, so the ground truth does not
  come from the encoder that wrote the fixture.
- **FLAC**: `total_samples` from STREAMINFO, which is exact by definition.

That ground-truth parse was cross-checked against `ffmpeg` (which trims gapless correctly): on all
20 library files and all 6 synthetic pairs, `ffmpeg`'s decoded sample count equals the parsed
declared count exactly. So a difference measured on iOS is AVFoundation's, not the parser's.

Fixtures live outside the repo (they are the owner's music). Three families:

1. **Real albums** — the two files either side of a real join, untouched, taken from the library.
2. **Exact-truth synthetic joins** — a continuous programme split at a sample offset that is not a
   multiple of 576/1152, both halves loud to the split (`ios/Probe/make-synth-fixtures.py`).
3. **Clips** — 3 s either side of the join, re-encoded so a real-time playback run is short.

The fixture directory is handed to the test as a build setting, not an environment variable:
`TEST_RUNNER_*` variables do not reach an app-hosted unit test, so it is baked into the probe
bundle's `Info.plist` from `$(GAPLESS_FIXTURES)`.

```sh
cd ios
xcodegen generate
xcodebuild test -project Cratarr.xcodeproj -scheme GaplessProbe \
  -destination "platform=iOS Simulator,name=iPhone 17" \
  -derivedDataPath build/gapless CODE_SIGNING_ALLOWED=NO \
  GAPLESS_FIXTURES=/path/to/fixtures
```

`-only-testing:GaplessProbe/GaplessProbeTests/testDecodeLength` is the measurement;
`testFileLengths` repeats it per file; `testPlaybackJoins` is a smoke test (see below).

### Three traps that cost time

1. **`TEST_RUNNER_` environment variables do not reach an app-hosted unit test.** Nothing arrives;
   the test simply sees an empty variable. Pass it as a build setting (`$(GAPLESS_FIXTURES)` into
   the bundle's Info.plist) or a scheme variable.
2. **An `MTAudioProcessingTap` cannot measure this.** It works — it fires for both items of a
   queue — but it counts frames per render buffer, and buffers are 4096 frames, so a 529-sample
   difference is invisible: every album reported the identical 143360 + 147456 frames. The tap is
   kept only as a smoke test that both items reach the renderer.
3. **A thrown XCTest on the simulator can hang the run.** `_recordIssue:` goes through
   CoreSymbolication, which on a deep concurrency stack took minutes instead of finishing. A probe
   should `print` its failure and return, not throw.
4. **An async test that is `@MainActor` must not `await fulfillment`.** The wait blocks the main
   queue, and AVPlayer reports "finished" through it — the run stalls instead of failing. Keep the
   test off the main actor, and put only the main-actor-isolated property assignments
   (`AVPlayerItem.audioMix`) inside a small `@MainActor` helper.
5. **The counter inside a tap needs a lock.** It is written on the audio thread and read on the
   test thread; Swift 6 refuses it as a data race, and it is one.

### What this does to the plan

- P3 (audio) is planned against `AVAudioEngine` with the app driving decode, not `AVQueuePlayer`.
- FLAC's zero is worth keeping: inside that engine, AVFoundation's FLAC decode is exact, so only
  MP3 needs sample accounting of its own.
- P3.2 (fetching over HTTP with byte ranges) inherits a stricter requirement: the sample count
  must be tracked wherever the bytes come from, and a stream that is cut short must be treated as
  short rather than as a whole file.
- `R1` in `ROADMAP.md` ("gapless fails on AVFoundation") is the branch that was taken.

### Not measured here

- A physical device. This ran on the iOS 27.3 simulator, which uses the same AVFoundation and
  CoreAudio framework builds, but the decode result is the part being trusted, not the renderer.
- Audio over HTTP. The library files were local files; P3.2 owns the streaming case.
