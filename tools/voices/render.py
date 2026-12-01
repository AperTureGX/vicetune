"""Renders every DJ line in scripts.py to voices/<STATION>/<category>-NN.mp3
and writes voices/manifest.json, which the app downloads.

Needs: pip install kokoro-onnx soundfile; ffmpeg with libmp3lame; the
Kokoro v1.0 model files (kokoro-v1.0.int8.onnx, voices-v1.0.bin) from
https://github.com/thewh1teagle/kokoro-onnx/releases/tag/model-files-v1.0

    python3 tools/voices/render.py MODEL.onnx VOICES.bin [--jobs 4]

The app speaks Claude's lines with the same Kokoro v1.0 voices (through
sherpa-onnx), so recorded and written lines sound like the same DJ.
"""

import argparse
import json
import os
import subprocess
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scripts import STATIONS  # noqa: E402

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
OUT = os.path.join(ROOT, "voices")

_kokoro = None


def _load(model, voices):
    global _kokoro
    if _kokoro is None:
        from kokoro_onnx import Kokoro
        _kokoro = Kokoro(model, voices)
    return _kokoro


def render(job):
    model, voices, voice, speed, text, path = job
    if os.path.exists(path):
        return path, None
    import soundfile as sf
    kokoro = _load(model, voices)
    samples, rate = kokoro.create(text, voice=voice, speed=speed, lang="en-us")
    with tempfile.NamedTemporaryFile(suffix=".wav", delete=False) as wav:
        sf.write(wav.name, samples, rate)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    # Level every line the same, trim the silence at the ends, and keep it
    # small: mono, 24 kHz, 48 kbit/s.
    subprocess.run(
        [
            "ffmpeg", "-y", "-loglevel", "error", "-i", wav.name,
            "-af", "silenceremove=start_periods=1:start_threshold=-50dB,areverse,"
                   "silenceremove=start_periods=1:start_threshold=-50dB,areverse,"
                   "loudnorm=I=-16:TP=-1.5:LRA=7",
            "-ar", "24000", "-ac", "1", "-c:a", "libmp3lame", "-b:a", "48k", path,
        ],
        check=True,
    )
    os.unlink(wav.name)
    return path, None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("model")
    parser.add_argument("voices")
    parser.add_argument("--jobs", type=int, default=4)
    args = parser.parse_args()

    jobs, manifest = [], {"version": 1, "engine": "kokoro-v1.0", "stations": []}
    for station in STATIONS:
        entry = {key: station[key] for key in ("station", "freq", "dj", "voice", "sid", "speed", "persona")}
        entry["lines"] = []
        for category, lines in station["lines"].items():
            for number, text in enumerate(lines, 1):
                name = f"{category}-{number:02d}.mp3"
                path = os.path.join(OUT, station["station"], name)
                entry["lines"].append({"category": category, "file": f"{station['station']}/{name}", "text": text})
                jobs.append((args.model, args.voices, station["voice"], station["speed"], text, path))
        manifest["stations"].append(entry)

    with ProcessPoolExecutor(max_workers=args.jobs) as pool:
        for index, (path, _) in enumerate(pool.map(render, jobs, chunksize=4), 1):
            if index % 20 == 0 or index == len(jobs):
                print(f"{index}/{len(jobs)} {os.path.relpath(path, ROOT)}", flush=True)

    with open(os.path.join(OUT, "manifest.json"), "w") as handle:
        json.dump(manifest, handle, indent=1, ensure_ascii=False)
    print("lines:", len(jobs))


if __name__ == "__main__":
    main()
