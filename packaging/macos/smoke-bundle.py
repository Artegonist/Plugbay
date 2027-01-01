#!/usr/bin/env python3
"""Exercise the packaged helper's process lifecycle without Bluetooth or capture."""

import json
from pathlib import Path
import subprocess
import sys


def main():
    app = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parents[2] / "dist/Plugbay.app"
    helper = app / "Contents/Helpers/PlugbayMenuBar.app/Contents/MacOS/PlugbayMenuBar"
    snapshot = json.dumps({"type": "snapshot", "generation": 0, "demo": True, "devices": []}) + chr(10)
    for mode in ("shutdown", "parent EOF"):
        with subprocess.Popen([str(helper)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True) as process:
            process.stdin.write(snapshot)
            if mode == "shutdown":
                process.stdin.write(json.dumps({"type": "shutdown"}) + chr(10))
                process.stdin.flush()  # Keep the parent's pipe open: shutdown must work on its own.
            else:
                process.stdin.close()
                process.stdin = None
            try:
                process.wait(timeout=12)
            except subprocess.TimeoutExpired:
                process.kill()
                _, error = process.communicate()
                raise RuntimeError(f"{mode}: helper did not exit: {error}") from None
            output, error = process.communicate()
            if process.returncode or output:
                raise RuntimeError(f"{mode}: exit {process.returncode}, stdout={output!r}, stderr={error!r}")
            print(f"{mode}: exit 0, no unsolicited commands")


if __name__ == "__main__":
    main()
