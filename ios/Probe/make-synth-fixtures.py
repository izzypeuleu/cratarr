#!/usr/bin/env python3
"""Build the exact-ground-truth gapless fixtures used by the P0.6 measurement.

A continuous programme is split into two halves at a sample offset that is deliberately not a
multiple of 576 or 1152, so the split cannot coincide with an MP3 frame boundary. Both halves stay
at full level right up to the split, so any sample the decoder adds on top of the declared length
is silence sitting next to loud music and cannot be mistaken for a musical tail.

Each half is encoded twice: MP3 (LAME, which writes delay/padding so the true length is declared)
and FLAC (lossless, no encoder delay). The result is one "album" per entry: two files whose declared
lengths sum exactly to the source length.

Usage:  make-synth-fixtures.py <output-directory>

Writes <out>/<album>/{a,b}.{mp3,flac} and <out>/manifest_synth.json, and verifies with ffmpeg that
each pair decodes to exactly the declared number of samples before reporting success.

Requires: ffmpeg, lame, flac on PATH.
"""
import json
import math
import os
import struct
import subprocess
import sys

SR = 44100
SPLIT_OFFSET = 317  # not a multiple of 576/1152

ALBUMS = [
    # (name, first-half seconds, second-half seconds, freq A, freq B, amplitude)
    ("sy1", 10.0, 10.0, 440.0, 880.0, 0.5),
    ("sy2", 8.0, 8.0, 220.0, 1760.0, 0.35),
    ("sy3", 6.0, 6.0, 1000.0, 500.0, 0.7),
]


def sh(cmd):
    result = subprocess.run(cmd, capture_output=True)
    if result.returncode != 0:
        sys.exit("FAILED %s\n%s" % (" ".join(cmd), result.stderr.decode("utf-8", "replace")[:1500]))
    return result.stdout


def write_wav16(path, samples):
    """Write float (l, r) frames as a 16-bit stereo WAV. Returns the frame count."""
    data = bytearray()
    for left, right in samples:
        data += struct.pack("<hh",
                            int(max(-1.0, min(1.0, left)) * 32767),
                            int(max(-1.0, min(1.0, right)) * 32767))
    header = b"RIFF" + struct.pack("<I", 36 + len(data)) + b"WAVE"
    header += b"fmt " + struct.pack("<IHHIIHH", 16, 1, 2, SR, SR * 4, 4, 16)
    header += b"data" + struct.pack("<I", len(data))
    with open(path, "wb") as handle:
        handle.write(header + data)
    return len(samples)


def decoded_frames(path):
    raw = sh(["ffmpeg", "-v", "error", "-i", path, "-f", "s16le", "-acodec", "pcm_s16le", "-"])
    return len(raw) // 4  # stereo, 16-bit


def main(out):
    os.makedirs(out, exist_ok=True)
    rows = []
    failures = 0
    for name, secs_a, secs_b, freq_a, freq_b, amplitude in ALBUMS:
        directory = os.path.join(out, name)
        os.makedirs(directory, exist_ok=True)
        frames_a = int(secs_a * SR) + SPLIT_OFFSET
        frames_b = int(secs_b * SR) - SPLIT_OFFSET
        a = [(amplitude * math.sin(2 * math.pi * freq_a * i / SR),) * 2 for i in range(frames_a)]
        b = [(amplitude * math.sin(2 * math.pi * freq_b * i / SR),) * 2 for i in range(frames_b)]
        wav_a = os.path.join(directory, "a.wav")
        wav_b = os.path.join(directory, "b.wav")
        write_wav16(wav_a, a)
        write_wav16(wav_b, b)
        sh(["lame", "--silent", "-b", "320", wav_a, os.path.join(directory, "a.mp3")])
        sh(["lame", "--silent", "-b", "320", wav_b, os.path.join(directory, "b.mp3")])
        sh(["flac", "-s", "-f", "-8", "-o", os.path.join(directory, "a.flac"), wav_a])
        sh(["flac", "-s", "-f", "-8", "-o", os.path.join(directory, "b.flac"), wav_b])
        for wav in (wav_a, wav_b):
            os.remove(wav)
        for ext in ("mp3", "flac"):
            got = decoded_frames(os.path.join(directory, "a." + ext)) \
                + decoded_frames(os.path.join(directory, "b." + ext))
            exact = got == frames_a + frames_b
            failures += 0 if exact else 1
            print("%-4s %-4s declared %d+%d  ffmpeg %d  %s" % (
                name, ext, frames_a, frames_b, got,
                "EXACT" if exact else "OFF %+d" % (got - frames_a - frames_b)))
            rows.append({"album": name, "format": ext,
                         "a": os.path.abspath(os.path.join(directory, "a." + ext)),
                         "b": os.path.abspath(os.path.join(directory, "b." + ext))})
    manifest = os.path.join(out, "manifest_synth.json")
    with open(manifest, "w") as handle:
        json.dump(rows, handle, indent=1)
    print("wrote", manifest, "with", len(rows), "joins")
    return 1 if failures else 0


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: make-synth-fixtures.py <output-directory>")
    sys.exit(main(sys.argv[1]))
