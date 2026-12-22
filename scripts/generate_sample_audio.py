#!/usr/bin/env python3
"""Generate spoken sample recordings for Cutterance.

Uses the macOS `say` and `afconvert` tools so the samples stay local and
reproducible. The interview tracks are aligned: each speaker is silent while
the other person talks.
"""

from __future__ import annotations

import array
import math
import os
import random
import subprocess
import tempfile
import wave
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
RECORDINGS = ROOT / "samples" / "recordings"
SAMPLE_RATE_HZ = 48_000
TURN_GAP_MS = 450
HOST_VOICE = "Samantha"
GUEST_VOICE = "Daniel (English (UK))"
SPEECH_RATE = 168


def main() -> None:
    RECORDINGS.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="cutterance-samples-") as scratch:
        scratch_dir = Path(scratch)
        write_solo(scratch_dir)
        write_interview(scratch_dir)
    print(f"Wrote sample recordings to {RECORDINGS}")


def write_solo(scratch_dir: Path) -> None:
    clips = [
        speak(scratch_dir, "solo-1", HOST_VOICE, "Welcome to Cutterance. This is a sample episode you can edit."),
        silence_frames(280),
        speak(scratch_dir, "solo-2", HOST_VOICE, "Um, the idea is simple. You delete a sentence, and the recording follows."),
        silence_frames(1400),
        speak(scratch_dir, "solo-3", HOST_VOICE, "After that pause, we talk about names. Maya Chen joined the show last week."),
        silence_frames(280),
        speak(
            scratch_dir,
            "solo-4",
            HOST_VOICE,
            "The transcript might spell Cutterance as Cuttrance. Check the names list.",
        ),
        silence_frames(280),
        speak(scratch_dir, "solo-5", HOST_VOICE, "Uh, try cutting a filler, then export the episode."),
    ]
    write_wav(RECORDINGS / "solo-first-cut.wav", concat(clips))


def write_interview(scratch_dir: Path) -> None:
    turns = [
        ("host", "Welcome back. Today we are talking about local editing."),
        ("guest", "Thanks for having me. I keep recordings on my own computer."),
        ("host", "Why does that matter for a podcast?"),
        ("guest", "Um, because the transcript and the audio never have to leave the machine."),
        ("host", "Let's try a noisy take. Can you hear the room?"),
        ("guest", "Yes. Turn on noise cleanup for this track and listen again."),
    ]
    host_parts: list[bytes] = []
    guest_parts: list[bytes] = []
    for index, (speaker, text) in enumerate(turns):
        voice = HOST_VOICE if speaker == "host" else GUEST_VOICE
        clip = speak(scratch_dir, f"interview-{index}", voice, text)
        gap = silence_frames(TURN_GAP_MS)
        if speaker == "host":
            host_parts.extend([clip, gap])
            guest_parts.extend([silence_frames(duration_ms(clip)), gap])
        else:
            guest_parts.extend([clip, gap])
            host_parts.extend([silence_frames(duration_ms(clip)), gap])
    write_wav(RECORDINGS / "interview-host.wav", concat(host_parts))
    write_wav(RECORDINGS / "interview-guest.wav", add_room_noise(concat(guest_parts)))


def speak(scratch_dir: Path, stem: str, voice: str, text: str) -> bytes:
    aiff_path = scratch_dir / f"{stem}.aiff"
    wav_path = scratch_dir / f"{stem}.wav"
    subprocess.run(
        ["say", "-v", voice, "-r", str(SPEECH_RATE), "-o", str(aiff_path), text],
        check=True,
    )
    subprocess.run(
        [
            "afconvert",
            "-f",
            "WAVE",
            "-d",
            f"LEI16@{SAMPLE_RATE_HZ}",
            "-c",
            "1",
            str(aiff_path),
            str(wav_path),
        ],
        check=True,
    )
    return read_wav_frames(wav_path)


def read_wav_frames(path: Path) -> bytes:
    with wave.open(str(path), "rb") as reader:
        if reader.getnchannels() != 1 or reader.getsampwidth() != 2:
            raise RuntimeError(f"{path} must be 16-bit mono.")
        if reader.getframerate() != SAMPLE_RATE_HZ:
            raise RuntimeError(f"{path} must be {SAMPLE_RATE_HZ} Hz.")
        return reader.readframes(reader.getnframes())


def write_wav(path: Path, frames: bytes) -> None:
    with wave.open(str(path), "wb") as writer:
        writer.setnchannels(1)
        writer.setsampwidth(2)
        writer.setframerate(SAMPLE_RATE_HZ)
        writer.writeframes(frames)


def concat(parts: list[bytes]) -> bytes:
    return b"".join(parts)


def silence_frames(duration_ms: int) -> bytes:
    sample_count = int(SAMPLE_RATE_HZ * duration_ms / 1000)
    return b"\x00\x00" * sample_count


def duration_ms(frames: bytes) -> int:
    sample_count = len(frames) // 2
    return int(sample_count * 1000 / SAMPLE_RATE_HZ)


def add_room_noise(frames: bytes) -> bytes:
    samples = array.array("h")
    samples.frombytes(frames)
    rng = random.Random(7)
    noisy = array.array("h")
    for sample in samples:
        # Keep the silent turn-taking gaps silent so Whisper does not invent words.
        if sample == 0:
            noisy.append(0)
            continue
        hiss = int(rng.gauss(0, 520))
        hum = int(260 * math.sin(len(noisy) * 2 * math.pi * 60 / SAMPLE_RATE_HZ))
        mixed = max(-32767, min(32767, sample + hiss + hum))
        noisy.append(mixed)
    return noisy.tobytes()


if __name__ == "__main__":
    os.chdir(ROOT)
    main()
