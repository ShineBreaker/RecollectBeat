#!/usr/bin/env python3
"""Deterministically synthesize the RecollectBeat in-game sound set.

All files are mono 44100 Hz 16-bit PCM. The small amount of broadband
transient noise is generated from a fixed analytic hash, not an RNG, so
repeated runs produce byte-identical WAV files.
"""

from __future__ import annotations

import hashlib
import json
import math
import wave
from pathlib import Path

import numpy as np


SAMPLE_RATE = 44100
PEAK = 10.0 ** (-3.0 / 20.0)
ROOT = Path(__file__).resolve().parent
OUTPUT_DIR = ROOT / "game"


def times(duration: float) -> np.ndarray:
    return np.arange(round(duration * SAMPLE_RATE), dtype=np.float64) / SAMPLE_RATE


def normalize(signal: np.ndarray) -> np.ndarray:
    peak = float(np.max(np.abs(signal)))
    if peak == 0.0:
        raise ValueError("empty signal")
    return signal / peak * PEAK


def analytic_noise(count: int, seed: float) -> np.ndarray:
    """Return deterministic broadband noise in [-1, 1] without an RNG."""
    index = np.arange(count, dtype=np.float64)
    value = np.sin(index * 12.9898 + seed * 78.233) * 43758.5453123
    return 2.0 * (value - np.floor(value)) - 1.0


def one_pole_lowpass(signal: np.ndarray, cutoff: float) -> np.ndarray:
    if cutoff >= SAMPLE_RATE * 0.49:
        return signal
    alpha = 1.0 - math.exp(-2.0 * math.pi * cutoff / SAMPLE_RATE)
    output = np.empty_like(signal)
    state = 0.0
    for index, value in enumerate(signal):
        state += alpha * (value - state)
        output[index] = state
    return output


def fade_out(signal: np.ndarray, duration: float) -> np.ndarray:
    count = min(round(duration * SAMPLE_RATE), signal.size)
    if count <= 0:
        return signal
    envelope = np.ones(signal.size, dtype=np.float64)
    envelope[-count:] = np.linspace(1.0, 0.0, count, endpoint=True)
    return signal * envelope


def swept_sine(t: np.ndarray, start_hz: float, end_hz: float, duration: float) -> np.ndarray:
    phase = 2.0 * math.pi * (
        start_hz * t + 0.5 * (end_hz - start_hz) / duration * t * t
    )
    return np.sin(phase)


def hit_sound(
    duration: float,
    start_hz: float,
    end_hz: float,
    body_hz: float,
    lowpass_hz: float,
    decay: float,
    noise_gain: float,
    seed: float,
) -> np.ndarray:
    """Crisp transient plus a short pitched body; no fade-in on the attack."""
    t = times(duration)
    count = t.size
    envelope = np.exp(-t / decay)
    sweep = swept_sine(t, start_hz, end_hz, duration)
    body = np.sin(2.0 * math.pi * body_hz * t + 0.18)
    noise = np.diff(analytic_noise(count, seed), prepend=0.0)
    noise = one_pole_lowpass(noise, lowpass_hz)
    noise -= float(np.mean(noise))
    attack = noise * noise_gain * np.exp(-t / 0.0018)
    tone = 0.7 * sweep + 0.42 * body
    return normalize(fade_out((tone + attack) * envelope, 0.006))


def correct_chime() -> np.ndarray:
    """Bright JUST-accent chime: distinct from the percussive tap sounds.

    A short high bell (A6 with a fifth overtone) with a crystalline attack — the
    正解音 layered on top of the tap sound when a hit lands JUST.
    """
    duration = 0.18
    t = times(duration)
    envelope = np.exp(-t / 0.045)
    bell = (
        0.62 * np.sin(2.0 * math.pi * 1760.0 * t)
        + 0.30 * np.sin(2.0 * math.pi * 2640.0 * t + 0.3)
        + 0.12 * np.sin(2.0 * math.pi * 3520.0 * t + 0.9)
    )
    noise = np.diff(analytic_noise(t.size, 4.2), prepend=0.0)
    noise = one_pole_lowpass(noise, 9000.0)
    noise -= float(np.mean(noise))
    sparkle = noise * 0.5 * np.exp(-t / 0.0012)
    return normalize(fade_out((bell + sparkle) * envelope, 0.01))


def long_hold() -> np.ndarray:
    """Exactly periodic two-second pad: every component completes whole cycles."""
    duration = 2.0
    t = times(duration)
    signal = (
        0.48 * np.sin(2.0 * math.pi * 110.0 * t)
        + 0.34 * np.sin(2.0 * math.pi * 165.0 * t + 0.2)
        + 0.20 * np.sin(2.0 * math.pi * 220.0 * t + 1.1)
        + 0.13 * np.sin(2.0 * math.pi * 330.0 * t + 0.7)
        + 0.07 * np.sin(2.0 * math.pi * 440.0 * t + 1.7)
        + 0.035 * np.sin(2.0 * math.pi * 660.0 * t + 0.4)
    )
    # 0.5 Hz modulation and all partials complete an integer number of
    # cycles in 2 seconds, so the first and last samples join smoothly.
    signal *= 0.82 + 0.18 * np.cos(2.0 * math.pi * 0.5 * t)
    signal -= float(np.mean(signal))
    return normalize(signal)


def countdown() -> np.ndarray:
    """Three short ticks followed by one longer confirmation beep."""
    duration = 0.92
    output = np.zeros(round(duration * SAMPLE_RATE), dtype=np.float64)

    def add_beep(start: float, length: float, frequency: float, level: float) -> None:
        local_t = times(length)
        attack = 1.0 - np.exp(-local_t / 0.0010)
        envelope = attack * np.exp(-local_t / (length * 0.42))
        tone = np.sin(2.0 * math.pi * frequency * local_t)
        tone += 0.18 * np.sin(2.0 * math.pi * 2.0 * frequency * local_t + 0.3)
        tone = fade_out(tone * envelope * level, 0.004)
        start_index = round(start * SAMPLE_RATE)
        output[start_index : start_index + tone.size] += tone

    for start in (0.0, 0.22, 0.44):
        add_beep(start, 0.08, 880.0, 0.55)
    add_beep(0.66, 0.26, 1320.0, 0.85)
    return normalize(fade_out(output, 0.010))


def result_in() -> np.ndarray:
    """A rising five-note bell arpeggio."""
    duration = 1.6
    output = np.zeros(round(duration * SAMPLE_RATE), dtype=np.float64)
    notes = (
        (0.00, 523.25),
        (0.22, 659.25),
        (0.44, 783.99),
        (0.66, 1046.50),
        (0.88, 1318.51),
    )
    for start, frequency in notes:
        length = min(0.72, duration - start)
        local_t = times(length)
        attack = 1.0 - np.exp(-local_t / 0.004)
        envelope = attack * np.exp(-local_t / 0.42)
        tone = np.sin(2.0 * math.pi * frequency * local_t)
        tone += 0.30 * np.sin(2.0 * math.pi * 2.0 * frequency * local_t + 0.2)
        tone += 0.10 * np.sin(2.0 * math.pi * 3.0 * frequency * local_t + 1.4)
        start_index = round(start * SAMPLE_RATE)
        output[start_index : start_index + tone.size] += tone * envelope
    return normalize(fade_out(output, 0.12))


def decide() -> np.ndarray:
    """A short, dry rising two-note confirmation."""
    duration = 0.36
    output = np.zeros(round(duration * SAMPLE_RATE), dtype=np.float64)
    for start, frequency, level in ((0.0, 1318.51, 0.8), (0.12, 1975.53, 1.0)):
        length = 0.20
        local_t = times(length)
        attack = 1.0 - np.exp(-local_t / 0.0012)
        envelope = attack * np.exp(-local_t / 0.072)
        tone = np.sin(2.0 * math.pi * frequency * local_t)
        tone += 0.22 * np.sin(2.0 * math.pi * 2.0 * frequency * local_t + 0.1)
        start_index = round(start * SAMPLE_RATE)
        end = min(start_index + tone.size, output.size)
        output[start_index:end] += (tone * envelope * level)[: end - start_index]
    return normalize(fade_out(output, 0.008))


def write_wav(name: str, signal: np.ndarray) -> dict[str, object]:
    OUTPUT_DIR.mkdir(parents=True, exist_ok=True)
    path = OUTPUT_DIR / name
    pcm = np.rint(np.clip(signal, -1.0, 1.0) * 32767.0).astype("<i2")
    with wave.open(str(path), "wb") as output:
        output.setnchannels(1)
        output.setsampwidth(2)
        output.setframerate(SAMPLE_RATE)
        output.writeframes(pcm.tobytes())
    data = path.read_bytes()
    return {
        "file": name,
        "bytes": len(data),
        "sha256": hashlib.sha256(data).hexdigest(),
        "frames": pcm.size,
        "duration_s": round(pcm.size / SAMPLE_RATE, 6),
        "sample_rate": SAMPLE_RATE,
        "channels": 1,
        "bits_per_sample": 16,
    }


def main() -> int:
    sounds = (
        (
            "game.hit_just",
            "hit_just.wav",
            "High-passed deterministic noise attack over a downward 2400→420 Hz sweep and a 920 Hz body, 110 ms decay.",
            hit_sound(0.110, 2400.0, 420.0, 920.0, 14000.0, 0.036, 0.60, 1.0),
        ),
        (
            "game.hit_great",
            "hit_great.wav",
            "Same transient family with lower sweep and body, plus a 7 kHz lowpass for a duller tone.",
            hit_sound(0.120, 1850.0, 340.0, 690.0, 7000.0, 0.041, 0.48, 2.0),
        ),
        (
            "game.hit_good",
            "hit_good.wav",
            "Lowest and softest of the hit family, with a 3.6 kHz lowpass and reduced noise.",
            hit_sound(0.140, 1350.0, 260.0, 510.0, 3600.0, 0.048, 0.34, 3.0),
        ),
        (
            "game.long_hold",
            "long_hold.wav",
            "Two-second periodic 110/165/220/330/440/660 Hz pad with 0.5 Hz amplitude motion; exact loop.",
            long_hold(),
        ),
        (
            "game.hit_correct",
            "hit_correct.wav",
            "Bright A6 bell with fifth overtone — the 正解音 accent layered on JUST hits.",
            correct_chime(),
        ),
        (
            "game.countdown",
            "countdown.wav",
            "Three 880 Hz short ticks and one longer 1320 Hz beep inside 0.92 seconds.",
            countdown(),
        ),
        (
            "game.result_in",
            "result_in.wav",
            "Rising C5/E5/G5/C6/E6 bell arpeggio with soft second and third harmonics.",
            result_in(),
        ),
        (
            "game.decide",
            "decide.wav",
            "Dry rising E6→B6 two-note confirmation with a 1 ms attack and short decay.",
            decide(),
        ),
    )

    entries = []
    for key, filename, recipe, signal in sounds:
        entry = write_wav(filename, signal)
        entry["key"] = key
        entry["recipe"] = recipe
        entries.append(entry)

    manifest_path = OUTPUT_DIR / "MANIFEST.json"
    manifest_path.write_text(
        json.dumps(entries, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )
    total_bytes = sum(int(entry["bytes"]) for entry in entries) + len(
        manifest_path.read_bytes()
    )
    print(f"generated {len(entries)} WAV files")
    for entry in entries:
        print(
            f"{entry['key']}: {entry['file']} "
            f"{entry['duration_s']:.3f}s {entry['bytes']}B"
        )
    print(f"total_bytes_including_manifest={total_bytes}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
