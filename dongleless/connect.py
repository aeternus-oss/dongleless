"""Keep Lovense Connect reachable over a local debugging port."""

import base64
import http.client
import json
import logging
import ntpath
import os
import socket
import struct
import subprocess
import time
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from typing import Literal
from urllib.parse import urlsplit

State = Literal["ready", "waiting", "not_installed", "error"]

# Read-only: null in a window without `hy.toy`.
READ_TOY_STATE = (
    'typeof hy==="object"&&hy&&hy.toy?'
    "[hy.toy.dongleConnect===true,hy.toy.connectToyType,!!hy.toy.donglelessSync]:null"
)
DONGLE_IDENTITY = "D:107:AABBCCDDEEFF;"
# Lets Connect run without its USB adapter: marks the dongle as connected, gives it
# an identity only when no real dongle reported one, and hides the update overlay.
# Detects the features instead of comparing versions; false when they are missing.
UNLOCK_DONGLE_UI = """(function(){
if(typeof hy!=="object"||!hy||!hy.toy)return false;
var toy=hy.toy;
if(typeof toy.setConnectToyMethod!=="function"||!toy.serialPort)return false;
toy.dongleConnect=true;
var version=typeof toy.getDongleVersion==="function"?toy.getDongleVersion():toy.serialPort.version;
if(!version)toy.serialPort.version="D:107:AABBCCDDEEFF;";
Array.prototype.forEach.call(document.querySelectorAll(".dongleUpdate"),function(e){e.style.display="none"});
return true;
})()"""
SWITCH_TO_BLUETOOTH = 'hy.toy.connectToyType="bluetooth";hy.toy.setConnectToyMethod("bluetooth")'
# Two gaps in Connect's Bluetooth mode, filled in memory:
# - a toy card's switch asks the dongle to connect, even in Bluetooth mode, so it
#   is sent to the Bluetooth search Connect uses elsewhere;
# - the cards were set up while Connect was still on the dongle and never hear
#   about Bluetooth toys, so each change of a toy's state is copied to them.
# Returns false until Connect's interface exists.
REPAIR_BLUETOOTH = """(function(){
var root=Array.from(document.querySelectorAll("*")).find(function(e){return e.__vue__&&e.__vue__.$store});
if(!root)return false;
var store=root.__vue__.$store;
if(!hy.toy.donglelessConnectToy){
var connectToy=hy.toy.connectToy;
hy.toy.donglelessConnectToy=connectToy;
hy.toy.connectToy=function(id){return hy.toy.connectToyType==="bluetooth"?hy.toy.searchToys(id):connectToy.apply(this,arguments)};
}
if(!hy.toy.donglelessSync){
var seen={};
hy.toy.donglelessSync=setInterval(function(){
Object.keys(hy.toy.toys).forEach(function(id){
var toy=hy.toy.toys[id],now=[toy.status,toy.select,toy.battery].join("|");
if(seen[id]===now||!store.state.toys[id])return;
seen[id]=now;
var change={};
change[id]={status:toy.status,select:toy.select,battery:toy.battery};
store.dispatch("editOneToy",change);
});
},500);
}
return true;
})()"""
# How long a running Connect may stay unreachable before it counts as an error.
STARTUP_SECONDS = 60.0
# How long Connect must stay closed for its next appearance to count as a new launch.
# A shorter gap is Connect restarting itself.
CLOSED_SECONDS = 5.0

CONNECT_IMAGE_NAME = "Lovense_Connect.exe"
PORT_ARGUMENT = "--remote-debugging-port="
CLOSE_TIMEOUT_SECONDS = 10.0
SOCKET_TIMEOUT_SECONDS = 2.0

logger = logging.getLogger(__name__)


@dataclass(frozen=True)
class ConnectProcess:
    pid: int
    debugging_port: int | None


class DebuggerError(Exception):
    """The debugging port did not answer, or the page rejected an expression."""


def free_local_port() -> int:
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


class WindowsConnectProcesses:
    """The per-user install of Connect and its processes. Never writes to its folder."""

    def __init__(self, local_app_data: Path | str | None = None, system=None, popen=subprocess.Popen):
        if system is None:
            from dongleless.winprocess import WindowsProcessApi

            system = WindowsProcessApi()
        root = local_app_data or os.environ.get("LOCALAPPDATA")
        self._exe = Path(root) / "Lovense" / "Connect" / CONNECT_IMAGE_NAME if root else None
        self._system = system
        self._popen = popen

    def is_installed(self) -> bool:
        return self._exe is not None and self._exe.is_file()

    def running(self) -> list[ConnectProcess]:
        found = []
        for pid in self._own_processes():
            arguments = self._system.command_line(pid)
            if arguments is None:
                continue
            # Chromium's helper processes carry --type=; only the main one owns the port.
            if not any(argument.startswith("--type=") for argument in arguments):
                found.append(ConnectProcess(pid, _debugging_port(arguments)))
        return found

    def close(self) -> None:
        killed = []
        for pid in self._own_processes():
            try:
                if not self._system.kill(pid):
                    continue
            except OSError as error:
                raise OSError(f"Cannot close Connect process {pid}: {error!r}") from error
            killed.append(pid)
        alive = self._system.wait_gone(killed, timeout=CLOSE_TIMEOUT_SECONDS)
        if alive:
            raise OSError(f"Connect is still running: {alive}")

    def start(self, debugging_port: int) -> None:
        self._popen(
            [str(self._exe), f"{PORT_ARGUMENT}{debugging_port}"],
            cwd=str(self._exe.parent),
            creationflags=getattr(subprocess, "DETACHED_PROCESS", 0),
        )

    def _own_processes(self):
        """The pid of every process running from this user's install, helpers included."""
        if self._exe is None:
            return
        expected = ntpath.normcase(str(self._exe))
        for process in self._system.list_processes():
            if process.name.casefold() != CONNECT_IMAGE_NAME.casefold():
                continue
            path = self._system.image_path(process.pid)
            if path is not None and ntpath.normcase(path) == expected:
                yield process.pid


def _debugging_port(arguments: list[str]) -> int | None:
    for argument in arguments:
        value = argument.removeprefix(PORT_ARGUMENT)
        if value != argument and value.isdecimal():
            return int(value) or None
    return None


class CdpDebugger:
    """Chrome DevTools Protocol client for 127.0.0.1, just enough to evaluate an expression."""

    def pages(self, port: int) -> list[str]:
        connection = http.client.HTTPConnection("127.0.0.1", port, timeout=SOCKET_TIMEOUT_SECONDS)
        try:
            connection.request("GET", "/json/list")
            targets = json.loads(connection.getresponse().read())
            # Only the path is kept, so the address in the reply cannot redirect us elsewhere.
            return [
                urlsplit(target["webSocketDebuggerUrl"]).path
                for target in targets
                if target.get("type") in ("page", "webview") and "webSocketDebuggerUrl" in target
            ]
        except (OSError, http.client.HTTPException, ValueError, TypeError, AttributeError) as error:
            raise DebuggerError(f"Cannot list windows: {error!r}") from error
        finally:
            connection.close()

    def evaluate(self, port: int, page: str, expression: str) -> object:
        request = {"id": 1, "method": "Runtime.evaluate", "params": {"expression": expression, "returnByValue": True}}
        try:
            with (
                socket.create_connection(("127.0.0.1", port), timeout=SOCKET_TIMEOUT_SECONDS) as connection,
                connection.makefile("rb") as stream,
            ):
                _open_websocket(connection, stream, port, page)
                connection.sendall(_text_frame(json.dumps(request).encode()))
                reply = _read_reply(stream, request["id"])
            outcome = reply["result"]
            if "exceptionDetails" in outcome:
                raise DebuggerError(f"The page rejected the expression: {outcome['exceptionDetails']}")
            return outcome["result"].get("value")
        except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
            raise DebuggerError(f"Cannot evaluate: {error!r}") from error


def _open_websocket(connection: socket.socket, stream, port: int, path: str) -> None:
    key = base64.b64encode(os.urandom(16)).decode()
    connection.sendall(
        f"GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
        f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n".encode()
    )
    status = stream.readline()
    if status.split()[1:2] != [b"101"]:
        raise ValueError(f"WebSocket refused: {status!r}")
    while stream.readline() not in (b"\r\n", b""):
        pass


def _text_frame(payload: bytes) -> bytes:
    # Client frames must be masked (RFC 6455).
    if len(payload) < 126:
        header = bytes([0x81, 0x80 | len(payload)])
    else:
        header = bytes([0x81, 0x80 | 126]) + struct.pack(">H", len(payload))
    mask = os.urandom(4)
    return header + mask + bytes(byte ^ mask[index % 4] for index, byte in enumerate(payload))


def _read_exactly(stream, count: int) -> bytes:
    data = stream.read(count)
    if len(data) < count:
        raise ConnectionError("The debugging port closed the connection")
    return data


def _read_reply(stream, request_id: int) -> dict:
    message = b""
    while True:
        first, second = _read_exactly(stream, 2)
        length = second & 0x7F
        if length == 126:
            (length,) = struct.unpack(">H", _read_exactly(stream, 2))
        elif length == 127:
            (length,) = struct.unpack(">Q", _read_exactly(stream, 8))
        payload = _read_exactly(stream, length)
        opcode = first & 0x0F
        if opcode == 0x8:
            raise ConnectionError("The debugging port closed the connection")
        if opcode > 0x8:
            continue
        message += payload
        if first & 0x80:
            reply = json.loads(message)
            if reply.get("id") == request_id:
                return reply
            message = b""


class ConnectController:
    def __init__(self, processes, debugger, clock: Callable[[], float] = time.monotonic):
        self._processes = processes
        self._debugger = debugger
        self._clock = clock
        self._restart_spent = False
        self._closed_since: float | None = None
        self._unreachable_since: float | None = None
        self._attached_pid: int | None = None

    def tick(self) -> State:
        try:
            return self._advance()
        except OSError:
            logger.exception("Cannot manage the Connect process")
            return "error"

    def close(self) -> None:
        try:
            self._processes.close()
        except OSError:
            logger.exception("Cannot close Connect")

    def _advance(self) -> State:
        if not self._processes.is_installed():
            return "not_installed"
        running = self._processes.running()
        if not running:
            return self._wait_for_launch()
        self._closed_since = None
        attached = next((found for found in running if found.debugging_port), None)
        if attached is None:
            return self._restart_once()
        if attached.pid != self._attached_pid:
            self._attached_pid = attached.pid
            self._unreachable_since = None
        try:
            return self._switch_to_bluetooth(attached.debugging_port)
        except DebuggerError as error:
            logger.debug("Debugging port %s: %s", attached.debugging_port, error)
            return self._unreachable()

    def _wait_for_launch(self) -> State:
        if self._closed_since is None:
            self._closed_since = self._clock()
        if self._clock() - self._closed_since >= CLOSED_SECONDS:
            self._restart_spent = False
        return "waiting"

    def _restart_once(self) -> State:
        if self._restart_spent:
            return "error"
        # Spent before trying, so that a failing close or start is not retried forever.
        self._restart_spent = True
        self._processes.close()
        self._processes.start(free_local_port())
        return "waiting"

    def _switch_to_bluetooth(self, port: int) -> State:
        for page in self._debugger.pages(port):
            toy = self._debugger.evaluate(port, page, READ_TOY_STATE)
            if toy is None:
                continue
            self._restart_spent = False
            if self._debugger.evaluate(port, page, UNLOCK_DONGLE_UI) is not True:
                return self._unreachable()
            self._unreachable_since = None
            _, connect_type, repaired = toy
            if connect_type != "bluetooth":
                self._debugger.evaluate(port, page, SWITCH_TO_BLUETOOTH)
            if not repaired:
                self._debugger.evaluate(port, page, REPAIR_BLUETOOTH)
            return "ready"
        return self._unreachable()

    def _unreachable(self) -> State:
        if self._unreachable_since is None:
            self._unreachable_since = self._clock()
        return "error" if self._clock() - self._unreachable_since >= STARTUP_SECONDS else "waiting"
