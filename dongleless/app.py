"""The tray program: watch Connect, unlock it and show how it is going."""

import argparse
import ctypes
import logging
import os
import threading
from collections.abc import Callable
from logging.handlers import RotatingFileHandler
from pathlib import Path
from typing import Literal

from dongleless import inspect as connect_inspection
from dongleless import texts
from dongleless.connect import CdpDebugger, ConnectController, WindowsConnectProcesses
from dongleless.tray import NativeTray

State = Literal["ready", "waiting", "not_installed", "error"]

POLL_SECONDS = 1.0
# Local\ limits the name to one logon session, so each signed-in user gets an instance.
INSTANCE_MUTEX = "Local\\Dongleless"
ERROR_ALREADY_EXISTS = 183
LOG_BYTES = 1_000_000
ICON_COLORS = {
    "ready": "#2e9e44",
    "waiting": "#e0a100",
    "not_installed": "#8a8a8a",
    "error": "#c62828",
}

logger = logging.getLogger(__name__)


class Dongleless:
    """The running program: the Connect controller behind the tray icon."""

    def __init__(self, connect):
        self._connect = connect

    def poll(self) -> State:
        try:
            return self._connect.tick()
        # The loop behind the tray icon must outlive any single failed check.
        except Exception:
            logger.exception("Cannot check Dongleless")
            return "error"

    def shutdown(self) -> None:
        """Close Connect, so the toy disconnects."""
        self._connect.close()


def run_tray(
    program,
    words: dict[str, str],
    create_tray: Callable,
    stop: threading.Event,
    poll_seconds: float = POLL_SECONDS,
) -> None:
    """Show the tray icon and poll the program until Quit is picked."""
    state: State = "waiting"
    tray = create_tray(words[state], words[state], words["quit"], stop.set)
    tray.set_state(ICON_COLORS[state], words[state], words[state])

    # Polling and shutting down share this thread, so Quit cannot race a Connect restart.
    def watch(tray) -> None:
        nonlocal state
        try:
            while not stop.is_set():
                current = program.poll()
                if current != state:
                    state = current
                    tray.set_state(ICON_COLORS[state], words[state], words[state])
                stop.wait(poll_seconds)
        finally:
            try:
                program.shutdown()
            finally:
                tray.stop()

    tray.run(watch)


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
    program = Dongleless(ConnectController(WindowsConnectProcesses(), CdpDebugger()))
    run_tray(program, texts.for_user(), NativeTray, threading.Event())
    return 0


def main(
    argv: list[str] | None = None,
    tray=start_tray,
    inspect=connect_inspection.main,
) -> int:
    parser = argparse.ArgumentParser(prog="dongleless")
    parser.add_argument("command", nargs="?", default="tray", choices=("tray", "inspect-connect"))
    arguments = parser.parse_args(argv)
    if arguments.command == "inspect-connect":
        return inspect()
    return tray()
