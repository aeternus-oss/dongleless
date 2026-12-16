"""The tray program: serve the fake dongle, watch Connect and show how it is going."""

import argparse
import ctypes
import logging
import os
import threading
from collections.abc import Callable
from logging.handlers import RotatingFileHandler
from pathlib import Path
from typing import Literal

from dongleless import dongle, ports, texts
from dongleless.connect import CdpDebugger, ConnectController, WindowsConnectProcesses

State = Literal["ready", "waiting", "not_installed", "blocked", "missing", "error"]

POLL_SECONDS = 1.0
SERVER_STOP_SECONDS = 5.0
# Local\ limits the name to one logon session, so each signed-in user gets an instance.
INSTANCE_MUTEX = "Local\\Dongleless"
ERROR_ALREADY_EXISTS = 183
LOG_BYTES = 1_000_000
ICON_COLORS = {
    "ready": "#2e9e44",
    "waiting": "#e0a100",
    "not_installed": "#8a8a8a",
    "blocked": "#c62828",
    "missing": "#c62828",
    "error": "#c62828",
}

logger = logging.getLogger(__name__)


class Dongleless:
    """The running program: the fake dongle on its port and the Connect controller."""

    def __init__(self, connect, port_status: Callable, load_pair: Callable, serve: Callable):
        self._connect = connect
        self._port_status = port_status
        self._load_pair = load_pair
        self._serve = serve
        self._server: threading.Thread | None = None
        self._server_stop = threading.Event()
        self._served_port: str | None = None

    def poll(self) -> State:
        try:
            return self._check()
        # The loop behind the tray icon must outlive any single failed check.
        except Exception:
            logger.exception("Cannot check Dongleless")
            return "error"

    def shutdown(self) -> None:
        """Close Connect first, so the toy disconnects, then stop the fake dongle."""
        try:
            self._connect.close()
        finally:
            self._stop_server()

    def join_server(self, timeout: float) -> None:
        if self._server is not None:
            self._server.join(timeout)

    def _check(self) -> State:
        pair = self._load_pair()
        if pair is not None:
            # Serving before the tick, so a restarted Connect finds the dongle answering.
            self._serve_port(pair.program_side)
        connect_state = self._connect.tick()
        status = self._port_status()
        if status != "ok":
            return status
        if self._server is not None and not self._server.is_alive():
            return "error"
        return connect_state

    def _serve_port(self, port_name: str) -> None:
        if port_name == self._served_port:
            return
        self._stop_server()
        self._server_stop = threading.Event()
        self._server = threading.Thread(target=self._serve, args=(port_name, self._server_stop), daemon=True)
        self._server.start()
        self._served_port = port_name

    def _stop_server(self) -> None:
        self._server_stop.set()
        self.join_server(SERVER_STOP_SECONDS)


def run_tray(
    program,
    words: dict[str, str],
    pystray,
    draw_icon: Callable,
    stop: threading.Event,
    poll_seconds: float = POLL_SECONDS,
) -> None:
    """Show the tray icon and poll the program until Quit is picked."""
    state: State = "waiting"
    menu = pystray.Menu(
        pystray.MenuItem(lambda item: words[state], None, enabled=False),
        pystray.MenuItem(words["quit"], lambda icon, item: stop.set()),
    )
    icon = pystray.Icon("Dongleless", draw_icon(state), words[state], menu)

    # Polling and shutting down share this thread, so Quit cannot race a Connect restart.
    def watch(icon) -> None:
        nonlocal state
        try:
            icon.visible = True
            while not stop.is_set():
                current = program.poll()
                if current != state:
                    state = current
                    icon.icon = draw_icon(state)
                    icon.title = words[state]
                    icon.update_menu()
                stop.wait(poll_seconds)
        finally:
            try:
                program.shutdown()
            finally:
                icon.stop()

    icon.run(setup=watch)


def draw_icon(state: State):
    from PIL import Image, ImageDraw

    image = Image.new("RGBA", (64, 64))
    ImageDraw.Draw(image).ellipse((4, 4, 60, 60), fill=ICON_COLORS[state])
    return image


def claim_single_instance(kernel32=None, last_error: Callable[[], int] | None = None) -> bool:
    """Claim the session-wide mutex, which Windows releases when this process ends."""
    if kernel32 is None:
        kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
        last_error = ctypes.get_last_error
    # A handle does not fit the default C int result.
    kernel32.CreateMutexW.restype = ctypes.c_void_p
    handle = kernel32.CreateMutexW(None, False, INSTANCE_MUTEX)
    error = last_error()
    if not handle:
        raise OSError(f"Cannot create the single instance mutex: Windows error {error}")
    return error != ERROR_ALREADY_EXISTS


def log_handler(local_app_data: Path | str | None) -> logging.Handler:
    """A log file in the user's folder, because the tray program has no terminal."""
    if local_app_data:
        path = Path(local_app_data) / "Dongleless" / "dongleless.log"
        try:
            path.parent.mkdir(parents=True, exist_ok=True)
            return RotatingFileHandler(path, maxBytes=LOG_BYTES, backupCount=1, encoding="utf-8")
        except OSError as error:
            logger.warning("Cannot write %s: %s", path, error)
    return logging.StreamHandler()


def start_tray(claim: Callable[[], bool] = claim_single_instance) -> int:
    if not claim():
        return 0
    logging.basicConfig(
        level=logging.INFO,
        format="%(asctime)s %(levelname)s %(name)s: %(message)s",
        handlers=[log_handler(os.environ.get("LOCALAPPDATA"))],
    )
    import pystray

    program = Dongleless(
        connect=ConnectController(WindowsConnectProcesses(), CdpDebugger()),
        port_status=ports.status,
        load_pair=ports.load,
        serve=dongle.serve,
    )
    language_id = ctypes.WinDLL("kernel32").GetUserDefaultUILanguage()
    run_tray(program, texts.for_language(language_id), pystray, draw_icon, threading.Event())
    return 0


def main(argv: list[str] | None = None, tray=start_tray, setup=ports.main) -> int:
    parser = argparse.ArgumentParser(prog="dongleless")
    parser.add_argument("command", nargs="?", default="tray", choices=("tray", "setup"))
    parser.add_argument("action", nargs="?", choices=("install", "uninstall"))
    arguments = parser.parse_args(argv)
    if (arguments.command == "setup") != (arguments.action is not None):
        parser.error("setup takes install or uninstall; tray takes nothing")
    if arguments.command == "setup":
        return setup([arguments.action])
    return tray()
