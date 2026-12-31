#!/usr/bin/env python3
import ctypes
import os
import re
import signal
import socketserver
import subprocess
import sys
import tempfile
from pathlib import Path

PORT = 8790
END_WITH_THE_PARENT = 1
LIBC = ctypes.CDLL(None)
LIFE = Path(__file__).resolve().parent.parent / "target" / "debug" / "life"


def end_with_the_parent():
    LIBC.prctl(END_WITH_THE_PARENT, signal.SIGKILL)


def end(*_):
    sys.exit(0)


class Laptop:
    def __init__(self, samples: Path):
        self.samples = samples
        self.staying = None
        self.inviting = None
        self.fresh()

    def fresh(self):
        self.away()
        folder = Path(tempfile.mkdtemp(prefix="laptop-", dir=self.samples))
        self.env = os.environ | {
            "LIFE_DIR": str(folder / "life"),
            "XDG_STATE_HOME": str(folder / "state"),
            "LIFE_DEVICE": "desktop",
        }
        return "fresh"

    def start(self, *words):
        return subprocess.Popen(
            [LIFE, *words],
            env=self.env,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
            preexec_fn=end_with_the_parent,
        )

    def stay(self):
        self.stop(self.staying)
        self.staying = self.start("sync")
        return "stays"

    def away(self):
        self.stop(self.staying)
        self.stop(self.inviting)
        self.staying = self.inviting = None
        return "away"

    def code(self):
        self.stop(self.inviting)
        self.inviting = self.start("devices", "add")
        for line in self.inviting.stdout:
            if found := re.search(r"LIFE:\S+", line):
                return found[0]
        return "no code"

    def run(self, *words):
        done = subprocess.run([LIFE, *words], env=self.env, capture_output=True, text=True)
        return (done.stdout + done.stderr).strip().replace("\n", " | ")

    def has(self, text):
        logs = Path(self.env["LIFE_DIR"]).glob("events/*/*.jsonl")
        return "yes" if any(text in log.read_text() for log in logs) else "no"

    @staticmethod
    def stop(process):
        if process:
            process.kill()
            process.wait()


class Asked(socketserver.StreamRequestHandler):
    def handle(self):
        word, *rest = self.rfile.readline().decode().strip().split("\t")
        known = {name: getattr(laptop, name) for name in ("fresh", "stay", "away", "code", "run", "has")}
        self.wfile.write((known[word](*rest) + "\n").encode())


samples = Path(sys.argv[1]).resolve()
samples.mkdir(parents=True, exist_ok=True)
laptop = Laptop(samples)
for ending in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
    signal.signal(ending, end)
socketserver.TCPServer.allow_reuse_address = True
with socketserver.TCPServer(("127.0.0.1", PORT), Asked) as server:
    try:
        server.serve_forever()
    finally:
        laptop.away()
