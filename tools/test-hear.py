"""Hear whisper.cpp's own spoken sample with moonship-hear, as it is shipped.

    python3 -I tools/test-hear.py target/release-0.30.0/Moonship.app
    python3 -I tools/test-hear.py path/to/moonship-hear          (Linux)

Uses Whisper Tiny English and Silero, downloaded once into target/hear-models
at the revisions the catalog pins and checked by their SHA-256, and the WAV
in whisper.cpp's source archive that tools/hear.sh checked. No microphone.
"""
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tarfile
import time
import urllib.request

ROOT = Path(__file__).resolve().parent.parent
MODELS = ROOT / "target/hear-models"
ARCHIVE = ROOT / "target/whisper/whisper.cpp-v1.9.6.tar.gz"
FILES = {
    "ggml-tiny.en.bin": ("https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-tiny.en.bin",
                         "921e4cf8686fdd993dcd081a5da5b6c365bfde1162e72b08d75ac75289920b1f"),
    "ggml-silero-v6.2.0.bin": ("https://huggingface.co/ggml-org/whisper-vad/resolve/9ffd54a1e1ee413ddf265af9913beaf518d1639b/ggml-silero-v6.2.0.bin",
                               "2aa269b785eeb53a82983a20501ddf7c1d9c48e33ab63a41391ac6c9f7fb6987"),
}
SAID = "ask not what your country can do for you ask what you can do for your country"


def plain(text):
    # Letters and single spaces: Whisper's stops and capitals vary.
    return " ".join("".join(c if c.isalpha() else " " for c in text.lower()).split())


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def model(name):
    url, want = FILES[name]
    path = MODELS / name
    if not path.exists():
        MODELS.mkdir(parents=True, exist_ok=True)
        part = path.with_suffix(".part")
        with urllib.request.urlopen(url, timeout=120) as response, open(part, "wb") as f:
            while block := response.read(1 << 20):
                f.write(block)
        part.rename(path)
    assert sha256(path) == want, f"{path} is not the pinned file"
    return path


def sample(into):
    with tarfile.open(ARCHIVE) as archive:
        member = next(m for m in archive.getmembers() if m.name.endswith("/samples/jfk.wav"))
        data = archive.extractfile(member).read()
    path = into / "jfk.wav"
    path.write_bytes(data)
    return path, data


def pcm(wav):
    # The data chunk of a 16-bit mono WAV, as floats.
    at = 12
    while at + 8 <= len(wav):
        kind, size = wav[at:at + 4], struct.unpack("<I", wav[at + 4:at + 8])[0]
        if kind == b"data":
            body = wav[at + 8:at + 8 + size]
            return [v / 32768.0 for v in struct.unpack(f"<{len(body) // 2}h", body[:len(body) // 2 * 2])]
        at += 8 + size + (size & 1)
    raise AssertionError("no data in the sample")


class Helper:
    def __init__(self, program):
        # Nothing of this computer's environment: the Core starts it so.
        self.proc = subprocess.Popen([str(program)], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                     stderr=subprocess.PIPE, env={"PATH": "/usr/bin:/bin"})

    def send(self, line, data=b""):
        self.proc.stdin.write(line.encode() + b"\n" + data)
        self.proc.stdin.flush()

    def read(self, timeout=60):
        until = time.monotonic() + timeout
        line = self.proc.stdout.readline()
        assert line, ("the helper ended", self.proc.stderr.read().decode()[-2000:])
        assert time.monotonic() < until
        return json.loads(line)

    def until(self, key, timeout=60):
        seen = []
        while True:
            said = self.read(timeout)
            seen.append(said)
            assert "error" not in said, (said, seen)
            if key in said:
                return said, seen

    def end(self):
        self.send("quit")
        assert self.proc.wait(timeout=20) == 0, self.proc.stderr.read().decode()[-2000:]


def main():
    target = Path(sys.argv[1]).resolve()
    program = target / "Contents/Helpers/moonship-hear" if target.suffix == ".app" else target
    assert program.is_file(), f"no helper at {program}"
    tiny, silero = model("ggml-tiny.en.bin"), model("ggml-silero-v6.2.0.bin")
    work = Path(os.environ.get("TMPDIR", "/tmp")).resolve() / f"test-hear-{os.getpid()}"
    work.mkdir()
    try:
        wav_path, wav = sample(work)
        h = Helper(program)
        h.send(f"load 4 {tiny}")
        loaded, _ = h.until("loaded")
        print("loaded", loaded["loaded"], flush=True)
        h.send(f"vad {silero}")
        h.until("vad")

        # A whole file.
        h.send(f"file en 0 {wav_path}")
        done, seen = h.until("done")
        text = "".join(s["heard"]["settled"] for s in seen if "heard" in s)
        assert SAID in plain(text), text
        print("file:", text, flush=True)

        # As a microphone would give it: a tenth of a second at a time.
        samples = pcm(wav)
        h.send("start en 0")
        h.until("started")
        step = 1600
        for at in range(0, len(samples), step):
            piece = samples[at:at + step]
            h.send(f"chunk {len(piece) * 4}", struct.pack(f"<{len(piece)}f", *piece))
            time.sleep(0.1)
        # A second of silence, then stop.
        silence = struct.pack("<16000f", *([0.0] * 16000))
        h.send(f"chunk {len(silence)}", silence)
        h.send("stop")
        done, seen = h.until("done", timeout=120)
        settled = "".join(s["heard"]["settled"] for s in seen if "heard" in s)
        tentative = [s["heard"]["tentative"] for s in seen if "heard" in s and s["heard"]["tentative"]]
        assert SAID in plain(settled), settled
        assert tentative or any("slow" in s for s in seen), seen
        print("live: settled", repr(settled), "with", len(tentative), "tentative lines", flush=True)

        # Silence alone gives no words.
        h.send("start en 0")
        h.until("started")
        for _ in range(3):
            h.send(f"chunk {len(silence)}", silence)
        h.send("stop")
        done, seen = h.until("done")
        assert not any(s["heard"]["settled"] or s["heard"]["tentative"] for s in seen if "heard" in s), seen

        # Cancel ends without words; a language Whisper lacks is refused.
        h.send("start en 0")
        h.until("started")
        h.send("cancel")
        done, _ = h.until("done")
        assert done["done"]["cancelled"] is True
        h.send("start xx 0")
        assert "error" in h.read()
        h.end()

        # A chunk larger than the helper takes ends it, as a line it cannot read does.
        h = Helper(program)
        h.send("chunk 99999999")
        h.proc.stdin.close()
        assert h.proc.wait(timeout=20) == 0
        print("Hearing passed", flush=True)
    finally:
        for path in work.iterdir():
            path.unlink()
        work.rmdir()


if __name__ == "__main__":
    main()
