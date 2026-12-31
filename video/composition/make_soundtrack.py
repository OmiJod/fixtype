"""Makes assets/soundtrack.wav: a simple tune made here from scratch, plus the CC0 effects in assets/sfx.

Run from this folder: python make_soundtrack.py   (needs numpy and ffmpeg)
"""
import subprocess
import wave
from pathlib import Path

import numpy as np

RATE, LENGTH = 48000, 24.5
N = int(RATE * LENGTH)
SFX = Path("assets/sfx")
rng = np.random.default_rng(7)


def load(name):
    raw = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", str(SFX / name), "-ac", "1", "-ar", str(RATE), "-f", "f32le", "-"],
        check=True, capture_output=True).stdout
    sound = np.frombuffer(raw, np.float32).astype(float)
    return sound / (np.abs(sound).max() or 1)


def add(track, sound, at, gain):
    start = int(at * RATE)
    sound = sound[: N - start]
    track[start:start + len(sound)] += sound * gain


def hz(note):
    return 440 * 2 ** ((note - 69) / 12)


def soft(sound, cutoff):
    """Fade out everything above the cutoff."""
    spectrum = np.fft.rfft(sound)
    f = np.fft.rfftfreq(len(sound), 1 / RATE)
    return np.fft.irfft(spectrum / (1 + (f / cutoff) ** 4), len(sound))


def pluck(note, length=0.9):
    t = np.arange(int(length * RATE)) / RATE
    tone = sum(np.sin(2 * np.pi * hz(note) * k * t) / k ** 2.2 * np.exp(-t * (4 + 3 * k)) for k in range(1, 6))
    return tone * np.minimum(1, t / 0.004) * np.minimum(1, (length - t) / 0.05)


def pad(notes, length):
    t = np.arange(int(length * RATE)) / RATE
    tone = sum(np.sin(2 * np.pi * hz(n) * d * t + n) for n in notes for d in (0.998, 1.002))
    return tone * np.minimum(1, t / 0.5) * np.minimum(1, (length - t) / 0.5)


def kick():
    t = np.arange(int(0.28 * RATE)) / RATE
    return np.sin(2 * np.pi * (48 * t + 5 * (1 - np.exp(-t * 28)))) * np.exp(-t * 14)


def hat():
    t = np.arange(int(0.05 * RATE)) / RATE
    noise = rng.standard_normal(len(t))
    return (noise - soft(noise, 5000)) * np.exp(-t * 90)


# 120 beats a minute: one bar is 2 seconds. F, G, Em, Am ... ending on C.
F, G, EM, AM, C = (53, 57, 60, 64), (55, 59, 62, 64), (52, 55, 59, 62), (57, 60, 64, 67), (48, 55, 60, 64)
bars = [F, G, EM, AM, F, G, EM, AM, F, G, C, C]
music = np.zeros(N)
for bar, chord in enumerate(bars):
    start = bar * 2.0
    last = bar >= 10
    add(music, pad(chord, 2.4), start, 0.030)
    add(music, pluck(chord[0] - 12, 1.8), start, 0.30)
    if bar == 11:
        continue
    order = (0, 2, 1, 3, 2, 1, 3, 2) if not last else (0, 1, 2, 3)
    for i, step in enumerate(order):
        add(music, pluck(chord[step] + 12), start + i * 0.25, 0.13 if i % 2 == 0 else 0.09)
    if 1 <= bar < 10:
        for beat in range(4):
            add(music, kick(), start + beat * 0.5, 0.34 if beat % 2 == 0 else 0.20)
            add(music, hat(), start + beat * 0.5 + 0.25, 0.035)
music = soft(music, 4200)
t = np.arange(N) / RATE
music *= np.minimum(1, t / 0.15) * np.clip((LENGTH - t) / 2.0, 0, 1)
echo = np.zeros(N)
echo[int(0.375 * RATE):] = music[: -int(0.375 * RATE)] * 0.18
music += echo

effects = np.zeros(N)
keys = [load(p.name) for p in sorted(SFX.glob("keypress-*.wav"))]
for i in range(44):  # one per typed letter, as in index.html
    add(effects, keys[rng.integers(len(keys))], 0.35 + i * 2.25 / 44, rng.uniform(0.08, 0.14))
click, drop = load("click_002.ogg"), load("drop_001.ogg")
for at in (5.0, 5.25, 5.5):
    add(effects, keys[2], at, 0.40)
add(effects, drop, 5.9, 0.28)
add(effects, click, 7.33, 0.40)
add(effects, load("card-slide-1.ogg"), 8.48, 0.30)
add(effects, load("impactSoft_medium_001.ogg"), 8.5, 0.35)
add(effects, click, 13.8, 0.40)
add(effects, load("impactSoft_medium_004.ogg"), 14.3, 0.35)
add(effects, keys[5], 17.7, 0.40)
add(effects, drop, 17.78, 0.28)
add(effects, load("impactBell_heavy_000.ogg"), 19.4, 0.22)

mix = np.tanh((music * 0.9 + effects) * 1.1)
print("music peak %.2f, mix peak %.2f" % (np.abs(music).max(), np.abs(mix).max()))
with wave.open("assets/soundtrack.wav", "wb") as out:
    out.setnchannels(1)
    out.setsampwidth(2)
    out.setframerate(RATE)
    out.writeframes((np.clip(mix, -1, 1) * 32000).astype("<i2").tobytes())
