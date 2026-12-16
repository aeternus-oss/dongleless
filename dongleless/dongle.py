"""Fake dongle: stands in for the dongle on the program side of the port pair so Connect unlocks."""

import logging
import threading

BAUD_RATE = 115200
IO_TIMEOUT_SECONDS = 0.2
RETRY_SECONDS = 1.0
# Far longer than any request; only bytes that never end in a newline get this long.
MAX_PENDING_BYTES = 64 * 1024

logger = logging.getLogger(__name__)


def serve(port_name: str, stop: threading.Event, open_port=None) -> None:
    """Answer Connect on port_name until stop is set, reopening the port whenever it fails."""
    import serial

    open_port = open_port or serial.Serial
    failure_logged = False
    while not stop.is_set():
        try:
            port = open_port(
                port_name, baudrate=BAUD_RATE, timeout=IO_TIMEOUT_SECONDS, write_timeout=IO_TIMEOUT_SECONDS
            )
            try:
                failure_logged = False
                _answer(port, stop)
            finally:
                port.close()
        # pyserial's SerialException is an OSError.
        except OSError as error:
            if not failure_logged:
                logger.warning("%s is unavailable: %s", port_name, error)
                failure_logged = True
            stop.wait(RETRY_SECONDS)


def _answer(port, stop: threading.Event) -> None:
    import serial

    import sniff

    pending = b""
    while not stop.is_set():
        lines, pending = sniff.split_lines(pending + port.read(port.in_waiting or 1))
        # The tail is kept because an identity request is recognised by how a line ends.
        pending = pending[-MAX_PENDING_BYTES:]
        for line in lines:
            reply = sniff.reply_for(line)
            if reply is None:
                continue
            try:
                port.write(reply)
            except serial.SerialTimeoutException as error:
                logger.warning("Dropped reply %r: %s", reply, error)
