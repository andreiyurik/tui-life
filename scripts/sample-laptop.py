#!/usr/bin/env python3
import ctypes
import fcntl
import http.server
import json
import os
import pty
import re
import signal
import socketserver
import struct
import subprocess
import sys
import tempfile
import termios
import threading
from pathlib import Path

PORT = 8790
END_WITH_THE_PARENT = 1
LIBC = ctypes.CDLL(None)
LIFE = Path(__file__).resolve().parent.parent / "target" / "debug" / "life"


def end_with_the_parent():
    LIBC.prctl(END_WITH_THE_PARENT, signal.SIGKILL)


def end(*_):
    sys.exit(0)


class StandIn(http.server.BaseHTTPRequestHandler):
    lines = {
        "dentist": ["Call the dentist tomorrow"],
        "coffee": ["coffee 4.50 usd #food"],
        "shopping": [f"thing number {number} {number}.50 usd #food" for number in range(1, 13)],
    }
    requests = 0

    def log_message(self, *_):
        pass

    def tell(self, body, kind):
        self.send_response(200)
        self.send_header("content-type", kind)
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        if "/v1/models" in self.path:
            self.tell(json.dumps({"data": [{"id": "stand-in", "object": "model"}]}).encode(), "application/json")
        else:
            self.send_error(404)

    def do_POST(self):
        asked = json.loads(self.rfile.read(int(self.headers["content-length"])))
        if "messages" not in asked:
            return self.send_error(404)
        messages = asked["messages"]
        said = max(place for place, message in enumerate(messages) if message["role"] == "user")
        words = json.dumps(messages[said]["content"])[-200:].lower().split(" then ")
        done = sum(message["role"] == "tool" for message in messages[said:])
        if done >= len(words):
            delta, why = {"content": "That is all I did."}, "stop"
        else:
            StandIn.requests += done == 0
            lines = [line for word, lines in self.lines.items() if word in words[done] for line in lines]
            call = {"name": "add", "arguments": json.dumps({"lines": lines or ["Think about it"]})}
            delta, why = {"tool_calls": [{"index": 0, "id": f"call-{done}", "function": call}]}, "tool_calls"
        parts = [(delta, None), ({}, why)]
        told = [{"choices": [{"index": 0, "delta": part, "finish_reason": end}]} for part, end in parts]
        lines = [f"data: {json.dumps(one)}\n\n" for one in told] + ["data: [DONE]\n\n"]
        self.tell("".join(lines).encode(), "text/event-stream")


class Laptop:
    def __init__(self, samples: Path):
        self.samples = samples
        self.model = http.server.ThreadingHTTPServer(("127.0.0.1", 0), StandIn)
        threading.Thread(target=self.model.serve_forever, daemon=True).start()
        self.staying = None
        self.open_life = None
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
        self.folder = folder
        StandIn.requests = 0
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

    def open(self):
        self.close()
        tools, settings = self.folder / "bin", self.folder / "state" / "life"
        for made in (tools, settings, self.folder / "run"):
            made.mkdir(parents=True, exist_ok=True)
        (self.folder / "run").chmod(0o700)
        no_keys = tools / "secret-tool"
        no_keys.write_text("#!/bin/sh\nexit 1\n")
        no_keys.chmod(0o755)
        address = f"127.0.0.1:{self.model.server_port}/v1"
        chosen = {"agent": "local", "models": {}, "addresses": {"local": address}}
        (settings / "assistant.json").write_text(json.dumps(chosen))
        own = {
            "HOME": self.folder,
            "XDG_CONFIG_HOME": self.folder / "config",
            "XDG_DATA_HOME": self.folder / "share",
            "XDG_RUNTIME_DIR": self.folder / "run",
            "PATH": f"{tools}:/usr/bin",
            "TERM": "xterm-256color",
        }
        screen, terminal = pty.openpty()
        fcntl.ioctl(terminal, termios.TIOCSWINSZ, struct.pack("HHHH", 44, 150, 0, 0))
        self.open_life = subprocess.Popen(
            [LIFE],
            env=self.env | {name: str(value) for name, value in own.items()},
            stdin=terminal,
            stdout=terminal,
            stderr=terminal,
            start_new_session=True,
            preexec_fn=end_with_the_parent,
        )
        os.close(terminal)
        threading.Thread(target=self.look_at, args=(screen,), daemon=True).start()
        return "open"

    @staticmethod
    def look_at(screen):
        try:
            while os.read(screen, 65536):
                pass
        except OSError:
            os.close(screen)

    def close(self):
        self.stop(self.open_life)
        self.open_life = None
        return "closed"

    def heard(self):
        return str(StandIn.requests)

    def away(self):
        self.close()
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
        known = {name: getattr(laptop, name) for name in ("fresh", "stay", "away", "code", "run", "has", "open", "close", "heard")}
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
