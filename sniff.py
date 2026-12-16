# /// script
# requires-python = ">=3.10"
# dependencies = ["pyserial"]
# ///
"""Probe: stand in for the Lovense dongle on a virtual serial port and record what Connect sends."""

import argparse
import json
import sys
from datetime import datetime

import serial
from serial.tools import list_ports

DONGLE_IDENTITY_REQUEST = b"DeviceType;"
DONGLE_IDENTITY_REPLY = b"D:107:AABBCCDDEEFF;\r\n"
RESULT_BY_FUNC = {"init": 100, "search": 205, "stopSearch": 206}
BAUD_RATE = 115200
IO_TIMEOUT_SECONDS = 0.2


def split_lines(buffer: bytes) -> tuple[list[bytes], bytes]:
    *lines, remainder = buffer.split(b"\n")
    return [line.removesuffix(b"\r") for line in lines], remainder


def parse_request(line: bytes) -> dict | None:
    try:
        message = json.loads(line.decode("utf-8"))
    except (ValueError, RecursionError):
        return None
    if not isinstance(message, dict) or not isinstance(message.get("func"), str):
        return None
    return message


def is_identity_request(line: bytes) -> bool:
    # A firmware update attempt leaves unterminated binary bytes in front of the next request.
    return line.endswith(DONGLE_IDENTITY_REQUEST)


def reply_for(line: bytes) -> bytes | None:
    if is_identity_request(line):
        return DONGLE_IDENTITY_REPLY
    request = parse_request(line)
    if request is None or request.get("type") not in ("usb", "toy"):
        return None
    result = RESULT_BY_FUNC.get(request["func"])
    if result is None:
        return None
    reply = {"type": request["type"], "func": request["func"], "result": result}
    return json.dumps(reply, separators=(",", ":")).encode() + b"\r\n"


class Log:
    def __init__(self, stream):
        self.stream = stream

    def write(self, text: str) -> None:
        entry = f"{datetime.now().isoformat(timespec='milliseconds')} {text}"
        print(entry, flush=True)
        print(entry, file=self.stream, flush=True)


class Probe:
    """Answers like a dongle and remembers enough to give a verdict."""

    def __init__(self, port, log: Log, listen_only: bool):
        self.port = port
        self.log = log
        self.listen_only = listen_only
        self.pending = b""
        self.bytes_received = 0
        self.funcs_seen: set[str] = set()
        self.asked_for_dongle = False
        self.identity_sent = False
        self.pending_predates_reply = False
        self.accepted = False

    def listen(self) -> None:
        while True:
            chunk = self.port.read(self.port.in_waiting or 1)
            if not chunk:
                continue
            self.bytes_received += len(chunk)
            self.log.write(f"RX {chunk!r}")
            self.receive(chunk)

    def receive(self, chunk: bytes) -> None:
        replied_earlier = self.identity_sent
        lines, self.pending = split_lines(self.pending + chunk)
        for line in lines:
            self.handle(line, sent_after_reply=replied_earlier and not self.pending_predates_reply)
            self.pending_predates_reply = False
        if self.identity_sent and not replied_earlier:
            self.pending_predates_reply = bool(self.pending)

    def handle(self, line: bytes, sent_after_reply: bool) -> None:
        if is_identity_request(line):
            self.asked_for_dongle = True
        request = parse_request(line)
        if request is not None:
            self.funcs_seen.add(request["func"])
            self.accepted = self.accepted or sent_after_reply
        reply = None if self.listen_only else reply_for(line)
        if reply is not None:
            self.send(reply)

    def send(self, reply: bytes) -> None:
        try:
            self.port.write(reply)
        except serial.SerialTimeoutException as error:
            self.log.write(f"TX failed {reply!r}: {error}")
            return
        self.log.write(f"TX {reply!r}")
        if reply == DONGLE_IDENTITY_REPLY:
            self.identity_sent = True

    def verdict(self) -> str:
        if self.accepted:
            return "Connect accepted the dongle"
        if self.asked_for_dongle:
            return "Connect asked for the dongle"
        if self.bytes_received:
            return "data received, but no DeviceType; request"
        return "nothing received"

    def summarize(self, log_path: str) -> None:
        funcs = ", ".join(ascii(func)[1:-1] for func in sorted(self.funcs_seen))
        self.log.write(f"Bytes received: {self.bytes_received}")
        self.log.write(f"func values seen: {funcs or 'none'}")
        self.log.write(f"Verdict: {self.verdict()}")
        self.log.write(f"Log file: {log_path}")


def parse_arguments(argv: list[str] | None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", default="COM11", help="serial port to listen on (default: %(default)s)")
    parser.add_argument("--log", default="sniff.log", help="log file, appended to (default: %(default)s)")
    parser.add_argument("--listen-only", action="store_true", help="never reply")
    return parser.parse_args(argv)


def run(arguments: argparse.Namespace, log: Log, open_port) -> int:
    try:
        port = open_port(
            arguments.port,
            baudrate=BAUD_RATE,
            timeout=IO_TIMEOUT_SECONDS,
            write_timeout=IO_TIMEOUT_SECONDS,
        )
    except serial.SerialException as error:
        available = ", ".join(sorted(found.device for found in list_ports.comports()))
        log.write(f"Cannot open {arguments.port}: {error}")
        log.write(f"Available ports: {available or 'none'}")
        return 1
    probe = Probe(port, log, arguments.listen_only)
    exit_code = 0
    try:
        log.write(f"Listening on {arguments.port} at {BAUD_RATE} 8N1. Press Ctrl+C to stop.")
        probe.listen()
    except KeyboardInterrupt:
        pass
    except serial.SerialException as error:
        log.write(f"Lost {arguments.port}: {error}")
        exit_code = 1
    finally:
        port.close()
    probe.summarize(arguments.log)
    return exit_code


def main(argv: list[str] | None = None, open_port=serial.Serial) -> int:
    arguments = parse_arguments(argv)
    try:
        with open(arguments.log, "a", encoding="utf-8") as stream:
            return run(arguments, Log(stream), open_port)
    except OSError as error:
        print(f"Cannot write log file {arguments.log}: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
