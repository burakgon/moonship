"""Emit alternating light, heavy and idle periods inside the test profile."""

import sys
import time
from pathlib import Path


def produce(directory, seconds):
    ready = directory / "start-output"
    deadline = time.monotonic() + 60
    while not ready.exists():
        if time.monotonic() > deadline:
            raise SystemExit("No first frame from the test simulator")
        time.sleep(0.02)
    stop = directory / "stop-output"
    count = lines = 0
    start = time.monotonic()
    while (elapsed := time.monotonic() - start) < seconds and not stop.exists():
        phase = elapsed % 30
        if phase < 5:
            rows = 2
        elif phase < 12:
            rows = 30
        elif phase < 16:
            rows = 650
        elif phase < 20:
            rows = 1
        else:
            time.sleep(0.07)
            continue
        data = "".join(
            f"\033[38;2;119;221;191m ✓ \033[0m{index:07d}  \033[38;5;110mDönüş\033[0m   漢字   🚀\n"
            for index in range(lines, lines + rows)
        ).encode("utf-8")
        sys.stdout.buffer.write(data)
        sys.stdout.buffer.flush()
        count += len(data)
        lines += rows
        time.sleep(0.03 if rows < 30 else 0.045)
    marker = (directory / "output-marker").read_text()
    elapsed = time.monotonic() - start
    (directory / "output-total").write_text(f"{lines} lines, {count} bytes")
    print(f"\033[2J\033[H\033[32m✓\033[0m  Finished  ·  {elapsed:.0f} s\n"
          f"   {lines:,} lines\n   {count:,} bytes\n   {marker}", flush=True)
    # Leave the terminal alive until the harness releases the fixture.
    time.sleep(60)


if __name__ == "__main__":
    root = Path(sys.argv[1])
    duration = int(sys.argv[2])
    if not root.name.startswith(".moonship-check.") or not (root / "configuration").is_file():
        raise SystemExit("Use the temporary host from integration.sh")
    if not 30 <= duration <= 3600:
        raise SystemExit("Specify a duration between 30 and 3600 seconds")
    produce(root, duration)
