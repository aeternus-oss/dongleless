import os
import select
import threading

import pytest
import serial

import sniff
from dongleless import dongle

if os.name == "posix":
    import tty


class FakePort:
    """Hands out one chunk per read, idles on None, and requests a stop once exhausted."""

    def __init__(self, stop, *chunks):
        self.stop = stop
        self.chunks = list(chunks)
        self.written = []
        self.closed = False

    @property
    def in_waiting(self):
        return len(self.chunks[0] or b"") if self.chunks else 0

    def read(self, size):
        if not self.chunks:
            self.stop.set()
            return b""
        return self.chunks.pop(0) or b""

    def write(self, data):
        self.written.append(data)

    def close(self):
        self.closed = True


def serve_chunks(*chunks):
    stop = threading.Event()
    port = FakePort(stop, *chunks)
    dongle.serve("COM11", stop, open_port=lambda name, **settings: port)
    return port


def test_connect_asking_for_the_dongle_gets_the_identity():
    port = serve_chunks(b"DeviceType;\r\n")

    assert port.written == [b"D:107:AABBCCDDEEFF;\r\n"]


IDENTITY_REPLY = b"D:107:AABBCCDDEEFF;\r\n"


class RecordingStop(threading.Event):
    """Records waits and returns at once, so retries do not slow the tests down."""

    def __init__(self):
        super().__init__()
        self.waits = []

    def wait(self, timeout=None):
        self.waits.append(timeout)
        return self.is_set()


def serve_ports(stop, *ports):
    """Each open takes the next item: a port to hand out, or an error to raise."""
    remaining = list(ports)

    def open_port(name, **settings):
        item = remaining.pop(0)
        if isinstance(item, Exception):
            raise item
        return item

    dongle.serve("COM11", stop, open_port=open_port)
    assert remaining == []


def test_requests_split_across_reads_or_sharing_one_read_are_each_answered():
    port = serve_chunks(b"Devi", None, b'ceType;\r\n{"type":"usb","func":"init"}\r\n')

    assert port.written == [IDENTITY_REPLY, b'{"type":"usb","func":"init","result":100}\r\n']


def test_port_is_opened_at_the_dongle_baud_rate_with_finite_timeouts():
    stop = threading.Event()
    opened = []

    def open_port(name, **settings):
        opened.append((name, settings))
        return FakePort(stop)

    dongle.serve("COM11", stop, open_port=open_port)

    assert opened == [("COM11", {"baudrate": 115200, "timeout": 0.2, "write_timeout": 0.2})]


def test_stopping_closes_the_port():
    assert serve_chunks(b"DeviceType;\r\n").closed


def test_a_stop_requested_beforehand_opens_nothing():
    stop = threading.Event()
    stop.set()

    serve_ports(stop)


def test_a_port_that_cannot_be_opened_is_retried_until_it_appears(caplog):
    stop = RecordingStop()
    port = FakePort(stop, b"DeviceType;\r\n")

    serve_ports(stop, serial.SerialException("busy"), serial.SerialException("busy"), port)

    assert port.written == [IDENTITY_REPLY]
    assert stop.waits == [1.0, 1.0]
    assert [record.getMessage() for record in caplog.records] == ["COM11 is unavailable: busy"]


class LostPort(FakePort):
    def read(self, size):
        if not self.chunks:
            raise serial.SerialException("device removed")
        return super().read(size)


def test_a_lost_port_is_closed_and_reopened_without_leftover_bytes():
    stop = RecordingStop()
    lost = LostPort(stop, b'{"type":"usb",')
    reopened = FakePort(stop, b'"func":"init"}\r\n', b"DeviceType;\r\n")

    serve_ports(stop, lost, reopened)

    assert lost.closed
    assert reopened.written == [IDENTITY_REPLY]


class UnreadPort(FakePort):
    """Times out on the first write, as when nothing reads the other side."""

    timed_out = False

    def write(self, data):
        if not self.timed_out:
            self.timed_out = True
            raise serial.SerialTimeoutException("write timeout")
        super().write(data)


def test_a_reply_nobody_reads_is_dropped_and_serving_continues():
    stop = threading.Event()
    port = UnreadPort(stop, b"DeviceType;\r\n", b"DeviceType;\r\n")

    serve_ports(stop, port)

    assert port.written == [IDENTITY_REPLY]


def test_endless_unterminated_bytes_do_not_grow_the_buffer(monkeypatch):
    longest = []
    split_lines = sniff.split_lines

    def recording_split_lines(buffer):
        longest.append(len(buffer))
        return split_lines(buffer)

    monkeypatch.setattr(sniff, "split_lines", recording_split_lines)

    port = serve_chunks(*[b"\x00" * 4096] * 40, b"DeviceType;\r\n")

    assert port.written == [IDENTITY_REPLY]
    assert max(longest) <= 70_000


@pytest.mark.skipif(not hasattr(os, "openpty"), reason="needs a pseudo-terminal")
def test_the_default_port_is_a_real_serial_port():
    connect_side, program_side = os.openpty()
    tty.setraw(program_side)
    stop = threading.Event()
    thread = threading.Thread(target=dongle.serve, args=(os.ttyname(program_side), stop))
    thread.start()
    try:
        received = b""
        for _ in range(20):
            if not received:
                os.write(connect_side, b"DeviceType;\r\n")
            while not received.endswith(b"\n") and select.select([connect_side], [], [], 0.25)[0]:
                received += os.read(connect_side, 100)
            if received.endswith(b"\n"):
                break
    finally:
        stop.set()
        thread.join(timeout=5)
        os.close(connect_side)
        os.close(program_side)

    assert received.startswith(IDENTITY_REPLY)
    assert not thread.is_alive()
