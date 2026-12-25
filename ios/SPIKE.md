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

**Question.** Does AVFoundation deliver a gapless join between two files? One number per format
decides it: how many samples of silence a join gains.

**Answer.** Measured in content, by playing the join and looking for silence around it.

| format | joins measured | samples of silence at the join |
|---|---|---|
| FLAC | 3 exact-truth | **0** |
| MP3 (LAME gapless header) | 3 exact-truth | **0** |

Zero is a measured zero, not an absence: the fixtures are loud right up to the split, and the
longest run of near-silence within ±0.5 s of the seam is **one sample** — a zero crossing of the
tone — for all six joins. The rendered programme also ends on exactly its last sample
(`lastLoud` = 881999 of 882000, 705599 of 705600, 529199 of 529200), so nothing is missing at the
other end either. MP3 and FLAC give identical numbers.

**Verdict: `AVAudioEngine`, scheduling `AVAudioFile`s back to back. No own decoder is needed.**

### A wrong answer, published and retracted

The first pass of this measurement said the opposite — that MP3 gained 529 samples (12 ms) on most
joins, up to 1058 (24 ms), unstably. That was an artefact of the instrument, and it is recorded here
because the trap is easy to fall into again.

It counted frames from `AVAssetReader`, which is not what a player does. Three things showed it up:

1. **The PCM width changed the answer.** The same file decoded to `declared + 529` samples as 16-bit
   and to exactly `declared` as float32, and on another file the two swapped. A decoder does not
   change its output length because the caller asked for a different sample format: that is a
   conversion-buffer boundary, not audio.
2. **`AVAudioFile` — the API an `AVAudioEngine` pipeline reads through — reports the length the
   container declares, exactly, on 20 of 23 library files.** Where it differs it is by one whole
   frame (1152 samples, 26 ms), on three files from a single album. It is never the 529.
3. **Content settled it.** The synthetic fixtures are loud to the split, so a gap would be visible as
   an interruption. There is none: see the table above.

So the number that stands is 0, and the earlier one was measuring the harness.

**One residual anomaly, stated rather than explained.** On 3 of the 23 library MP3s (all from one
album) AVFoundation reports and delivers exactly one frame more than the LAME header declares — 1152
samples, 26 ms. Two explanations were tested and both are refuted:

- **Not the padding value.** Files in the same sample with *larger* padding (1521, 1404, 1312, 1153)
  are exact; the three that overflow carry 1326, 1632 and 1527. No threshold separates them.
- **Not truncation.** Every one of the 23 files has exactly `frames + 1` physical MPEG frames, the
  extra one being the Xing/Info tag frame itself.

So the cause is inside AVFoundation and unidentified. A player therefore cannot assume the file API
is exact for every MP3: P3 must count the frames it actually receives rather than trust a declared
length, and treat "one frame extra" as ordinary rather than as a bug to chase.

**What is *not* measured:** `AVQueuePlayer`. The audio tap cannot resolve it (see the traps), so the
decision above rests on the engine path being measured exact — not on the player path being broken.
If `AVQueuePlayer` is ever reconsidered, it needs its own instrument.

### How it was measured

`ios/Probe/` is a test target, not a screen. The authoritative test is `testSeamContent`: it
schedules the two halves of a join on one `AVAudioPlayerNode`, renders the engine offline (manual
rendering mode, as fast as the machine allows), and inspects the rendered samples — the longest run
of near-silence around the seam, and the position of the last loud sample. Content, not counts.

Ground truth comes from the containers, parsed by `Probe/ContainerLength.swift` itself:

- **MP3**: `frames × 1152 − encoder delay − encoder padding`, from the Xing/Info + LAME tag.
- **FLAC**: `total_samples` from STREAMINFO, which is exact by definition.

That parse was cross-checked against `ffmpeg` (which trims gapless correctly): on all 20 library
files and all 6 synthetic pairs, `ffmpeg`'s decoded sample count equals the parsed declared count
exactly.

`testFileLengths` and `testDecodeVariants` remain in the target as the measurements that produced
the retracted answer and the correction. They report the `AVAssetReader` path and the `AVAudioFile`
path side by side; **none of them is the P0.6 number.**

Fixtures live outside the repo (they are the owner's music). Three families:

1. **Real albums** — the two files either side of a real join, untouched, taken from the library.
2. **Exact-truth synthetic joins** — a continuous programme split at a sample offset that is not a
   multiple of 576/1152, loud to the split (`ios/Probe/make-synth-fixtures.py`). These are the ones
   the verdict rests on, because only here does "silence" mean something.
3. **Clips** — 3 s either side of the join, for a real-time playback run.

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

### Traps that cost time

1. **`TEST_RUNNER_` environment variables do not reach an app-hosted unit test.** Nothing arrives;
   the test simply sees an empty variable. Pass it as a build setting (`$(GAPLESS_FIXTURES)` into
   the bundle's Info.plist) or a scheme variable.
2. **An `MTAudioProcessingTap` cannot measure this.** It works — it fires for both items of a
   queue — but it counts frames per render buffer, and buffers are 4096 frames, so a 529-sample
   difference is invisible: every album reported the identical 143360 + 147456 frames. The tap is
   kept only as a smoke test that both items reach the renderer.
3. **Any frame count taken from a streaming reader is suspect.** `AVAssetReader` changes its total
   with the PCM width the caller asks for, and between runs, because a partial conversion buffer is
   counted or dropped. Offline rendering then quantises the other way: the engine keeps producing
   silence after a schedule ends, and a completion callback arrives on a render-buffer boundary, so
   a capture that stops on "finished" is short by up to a buffer. Measure content, or render a fixed
   number of frames and inspect the seam.
4. **A thrown XCTest on the simulator can hang the run.** `_recordIssue:` goes through
   CoreSymbolication, which on a deep concurrency stack took minutes instead of finishing. A probe
   should `print` its failure and return, not throw.
5. **An async test that is `@MainActor` must not `await fulfillment`.** The wait blocks the main
   queue, and AVPlayer reports "finished" through it — the run stalls instead of failing. Keep the
   test off the main actor, and put only the main-actor-isolated property assignments
   (`AVPlayerItem.audioMix`) inside a small `@MainActor` helper.
6. **The counter inside a tap needs a lock.** It is written on the audio thread and read on the
   test thread; Swift 6 refuses it as a data race, and it is one.

### What this does to the plan

- P3 (audio) is planned against `AVAudioEngine` scheduling `AVAudioFile`s, not `AVQueuePlayer`, and
  needs no decoder of its own.
- Both formats are exact through that path, so P3 can keep one code path for both.
- Because of the three anomalous library files, P3 must track the frames it actually receives and
  not assume a container's declared length is what arrives.
- P3.2 (fetching over HTTP with byte ranges) inherits a stricter requirement: the sample count
  must be tracked wherever the bytes come from, and a stream that is cut short must be treated as
  short rather than as a whole file.
- `R1` in `ROADMAP.md` ("gapless fails on AVFoundation") was *not* taken: AVFoundation's file API
  is exact on the fixtures, so the failure that rule anticipated did not show up.

### Not measured here

- A physical device. This ran on the iOS 27.3 simulator, with the same AVFoundation and CoreAudio
  framework builds, and offline rendering is sample-exact by construction — but offline rendering
  also bypasses the real-time renderer and the audio hardware, so the device run (P0.7, and P0.6
  again on the iPad) is still the confirmation.
- Audio over HTTP. The library files were local files; P3.2 owns the streaming case.
