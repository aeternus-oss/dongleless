import math
import re
from types import SimpleNamespace

import pytest
import serial

import sniff


def test_message_split_across_two_reads_is_joined():
    lines, rest = sniff.split_lines(b"Devi")
    assert (lines, rest) == ([], b"Devi")

    lines, rest = sniff.split_lines(rest + b"ceType;\r\n")
    assert (lines, rest) == ([b"DeviceType;"], b"")


def test_two_messages_in_one_read_keep_the_unfinished_tail():
    assert sniff.split_lines(b"one\r\ntwo\nthr") == ([b"one", b"two"], b"thr")


def test_device_type_is_answered_as_a_current_dongle():
    assert sniff.reply_for(b"DeviceType;") == b"D:107:AABBCCDDEEFF;\r\n"


@pytest.mark.parametrize(
    ("request_line", "reply"),
    [
        (b'{"type":"usb","func":"init"}', b'{"type":"usb","func":"init","result":100}\r\n'),
        (b'{"type":"toy","func":"search"}', b'{"type":"toy","func":"search","result":205}\r\n'),
        (b'{"type":"usb","func":"stopSearch"}', b'{"type":"usb","func":"stopSearch","result":206}\r\n'),
    ],
)
def test_dongle_requests_get_a_result_echoing_type_and_func(request_line, reply):
    assert sniff.reply_for(request_line) == reply


@pytest.mark.parametrize(
    "line",
    [
        b'{"type":"usb","func":"DFU"}',
        b'{"type":"toy","func":"command","cmd":"Vibrate:5;"}',
        b'{"type":"toy","func":["search"]}',
        b'{"func":"search"}',
        b'["search"]',
        b"DeviceType",
        b"\xff\xfe\x00",
        b"[" * 100_000,
        b"",
    ],
)
def test_anything_else_gets_no_reply(line):
    assert sniff.reply_for(line) is None


class FakePort:
    """Hands out one chunk per read, idles on None, then acts as Ctrl+C."""

    def __init__(self, *chunks):
        self.chunks = list(chunks)
        self.written = []
        self.closed = False

    @property
    def in_waiting(self):
        return len(self.chunks[0] or b"") if self.chunks else 0

    def read(self, size):
        if not self.chunks:
            raise KeyboardInterrupt
        return self.chunks.pop(0) or b""

    def write(self, data):
        self.written.append(data)

    def close(self):
        self.closed = True


def run_probe(tmp_path, port, *extra_args):
    log_path = tmp_path / "probe.log"
    opened = []

    def open_port(name, **settings):
        opened.append((name, settings["baudrate"]))
        return port

    code = sniff.main(["--log", str(log_path), *extra_args], open_port=open_port)
    return code, opened, log_path.read_text(encoding="utf-8")


def test_opens_com11_at_115200_and_reports_nothing_received(tmp_path, capsys):
    port = FakePort(None)

    code, opened, log = run_probe(tmp_path, port)

    out = capsys.readouterr().out
    assert code == 0
    assert opened == [("COM11", 115200)]
    assert port.closed
    assert "Listening on COM11 at 115200 8N1" in out
    assert "Verdict: nothing received" in out
    assert str(tmp_path / "probe.log") in out.split("Verdict:")[1]
    assert "Verdict: nothing received" in log


def test_port_option_overrides_com11(tmp_path):
    _, opened, _ = run_probe(tmp_path, FakePort(), "--port", "COM7")

    assert opened == [("COM7", 115200)]


def test_replies_and_logs_split_and_invalid_input(tmp_path, capsys):
    port = FakePort(b"\xff\xfejunk\r\nDevice", None, b"Type;\r\n")

    _, _, log = run_probe(tmp_path, port)

    assert port.written == [b"D:107:AABBCCDDEEFF;\r\n"]
    assert r"RX b'\xff\xfejunk\r\nDevice'" in log
    assert r"RX b'Type;\r\n'" in log
    assert r"TX b'D:107:AABBCCDDEEFF;\r\n'" in log
    assert re.match(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}", log)
    out = capsys.readouterr().out
    assert r"TX b'D:107:AABBCCDDEEFF;\r\n'" in out
    assert "Bytes received: 21" in out
    assert "Verdict: Connect asked for the dongle" in out


def test_json_request_after_identity_reply_means_accepted(tmp_path, capsys):
    port = FakePort(
        b"DeviceType;\r\n",
        b'{"type":"usb","func":"init"}\n',
        b'{"type":"usb","func":"DFU"}\n',
    )

    run_probe(tmp_path, port)

    out = capsys.readouterr().out
    assert len(port.written) == 2
    assert "func values seen: DFU, init" in out
    assert "Verdict: Connect accepted the dongle" in out


@pytest.mark.parametrize(
    "chunks",
    [
        [b'DeviceType;\r\n{"type":"usb","func":"init"}\r\n'],
        [b'DeviceType;\r\n{"type":"usb",', b'"func":"init"}\r\n'],
    ],
)
def test_json_sent_before_the_identity_reply_could_be_seen_is_not_acceptance(tmp_path, capsys, chunks):
    run_probe(tmp_path, FakePort(*chunks))

    assert "Verdict: Connect asked for the dongle" in capsys.readouterr().out


def test_port_is_opened_with_a_finite_read_timeout_so_ctrl_c_is_seen(tmp_path):
    settings_used = {}

    def open_port(name, **settings):
        settings_used.update(settings)
        return FakePort()

    sniff.main(["--log", str(tmp_path / "probe.log")], open_port=open_port)

    timeout = settings_used.get("timeout")
    assert timeout is not None and math.isfinite(timeout) and timeout > 0


def test_listen_only_never_replies(tmp_path, capsys):
    port = FakePort(b'DeviceType;\r\n{"type":"usb","func":"init"}\r\n')

    run_probe(tmp_path, port, "--listen-only")

    assert port.written == []
    assert "Verdict: Connect asked for the dongle" in capsys.readouterr().out


def test_data_without_identity_request_is_not_reported_as_nothing(tmp_path, capsys):
    run_probe(tmp_path, FakePort(b"\x00\x01"))

    out = capsys.readouterr().out
    assert "Bytes received: 2" in out
    assert "Verdict: data received, but no DeviceType; request" in out


def test_unavailable_port_lists_the_others_and_fails(tmp_path, capsys, monkeypatch):
    monkeypatch.setattr(sniff.list_ports, "comports", lambda: [SimpleNamespace(device="COM3")])

    def open_port(name, **settings):
        raise serial.SerialException("could not open port")

    code = sniff.main(["--log", str(tmp_path / "probe.log")], open_port=open_port)

    out = capsys.readouterr().out
    assert code != 0
    assert "COM11" in out
    assert "Available ports: COM3" in out


def test_port_lost_while_running_still_reports_and_fails(tmp_path, capsys):
    class VanishingPort(FakePort):
        def read(self, size):
            raise serial.SerialException("device removed")

    code, _, log = run_probe(tmp_path, VanishingPort())

    assert code != 0
    assert "device removed" in log
    assert "Verdict: nothing received" in capsys.readouterr().out


def test_blocked_write_is_logged_and_the_probe_keeps_running(tmp_path, capsys):
    class BlockedPort(FakePort):
        def write(self, data):
            raise serial.SerialTimeoutException("write timeout")

    _, _, log = run_probe(tmp_path, BlockedPort(b"DeviceType;\r\n", b"again\r\n"))

    assert "write timeout" in log
    assert r"RX b'again\r\n'" in log
    assert "Verdict: Connect asked for the dongle" in capsys.readouterr().out


def test_device_type_is_answered_after_unterminated_binary_noise():
    noise = b"\xc0\xd1N\x01\xe0\x00\x00\xb0\xc0"

    assert sniff.reply_for(noise + b"DeviceType;") == b"D:107:AABBCCDDEEFF;\r\n"
