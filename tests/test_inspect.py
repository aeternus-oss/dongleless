import json
import struct

from dongleless import inspect
from dongleless.connect import ConnectProcess, DebuggerError

FUSE_SENTINEL = b"dL7pKGdnNz796PbbjQWNKmHXBZaB9tsX"


class FakeProcesses:
    def __init__(self, *running, installed=True):
        self.installed = installed
        self.processes = list(running)
        self.closes = 0
        self.starts = 0

    def is_installed(self):
        return self.installed

    def running(self):
        return list(self.processes)

    def close(self):
        self.closes += 1

    def start(self, debugging_port):
        self.starts += 1


class FakeDebugger:
    def __init__(self, answers=None, fail_pages=False):
        self.answers = answers or {}
        self.fail_pages = fail_pages
        self.evaluated = []

    def pages(self, port):
        if self.fail_pages:
            raise DebuggerError("refused")
        return list(self.answers)

    def evaluate(self, port, page, expression):
        self.evaluated.append((port, page, expression))
        answer = self.answers[page]
        if isinstance(answer, Exception):
            raise answer
        return answer


def version_resource(major, minor, build, revision):
    return struct.pack(
        "<IIIIII", 0xFEEF04BD, 0x00010000, (major << 16) | minor, (build << 16) | revision, 0, 0
    )


def install_connect(local_app_data, exe_bytes=b"MZ", resources=()):
    folder = local_app_data / "Lovense" / "Connect"
    folder.mkdir(parents=True)
    (folder / "Lovense_Connect.exe").write_bytes(exe_bytes)
    for relative in resources:
        path = folder / "resources" / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(b"")
    return folder


def test_report_has_file_and_page_parts_without_touching_connect(tmp_path):
    exe = b"MZ" + version_resource(1, 2, 3, 4) + b"pad" + FUSE_SENTINEL + bytes([1, 3]) + b"01r" + b"tail"
    folder = install_connect(
        tmp_path,
        exe,
        resources=(
            "app.asar",
            "app.asar.unpacked/node_modules/@serialport/bindings-cpp/build/Release/bindings.node",
            "locales/en.json",
        ),
    )
    page_answer = {"require": "function", "process": "object", "serial_modules": ["serialport"]}
    processes = FakeProcesses(ConnectProcess(pid=7, debugging_port=9333), ConnectProcess(pid=8, debugging_port=None))
    debugger = FakeDebugger({"/devtools/page/A": page_answer})

    report = inspect.inspect_connect(processes, debugger, tmp_path)

    assert report["install_path"] == str(folder)
    assert report["version"] == "1.2.3.4"
    assert report["electron"]["fuse_version"] == 1
    assert report["electron"]["fuse_wire"] == "01r"
    assert report["electron"]["fuses"]["RunAsNode"] == "disabled"
    assert report["electron"]["fuses"]["EnableCookieEncryption"] == "enabled"
    assert report["electron"]["fuses"]["EnableNodeOptionsEnvironmentVariable"] == "removed"
    assert report["serial_hints"] == [
        "app.asar.unpacked/node_modules/@serialport/bindings-cpp/build/Release/bindings.node"
    ]
    assert report["cdp"] == {"port": 9333, "pages": [{"page": "/devtools/page/A", "result": page_answer}]}
    assert processes.closes == 0 and processes.starts == 0
    assert [expression for _, _, expression in debugger.evaluated] == [inspect.INSPECT_EXPRESSION]


def test_not_electron_without_the_fuse_sentinel(tmp_path):
    install_connect(tmp_path, b"MZ plain nw.exe")

    report = inspect.inspect_connect(FakeProcesses(), FakeDebugger(), tmp_path)

    assert report["electron"] == "not Electron"
    assert report["version"] is None


def test_without_a_debugging_port_cdp_is_unavailable_with_a_hint(tmp_path):
    install_connect(tmp_path)
    processes = FakeProcesses(ConnectProcess(pid=7, debugging_port=None))

    report = inspect.inspect_connect(processes, FakeDebugger(), tmp_path)

    assert report["cdp"] == "unavailable"
    assert "Dongleless" in report["cdp_hint"]
    assert processes.closes == 0 and processes.starts == 0


def test_not_installed_reports_it(tmp_path):
    report = inspect.inspect_connect(FakeProcesses(installed=False), FakeDebugger(), tmp_path)

    assert report["installed"] is False
    assert report["cdp"] == "unavailable"


def test_page_and_listing_errors_are_recorded(tmp_path):
    install_connect(tmp_path)
    running = FakeProcesses(ConnectProcess(pid=7, debugging_port=9333))

    failing_page = inspect.inspect_connect(running, FakeDebugger({"/p": DebuggerError("boom")}), tmp_path)
    failing_list = inspect.inspect_connect(running, FakeDebugger(fail_pages=True), tmp_path)

    assert failing_page["cdp"]["pages"] == [{"page": "/p", "error": "boom"}]
    assert failing_list["cdp"] == {"port": 9333, "error": "refused"}


def test_main_writes_the_report_to_local_app_data(tmp_path):
    install_connect(tmp_path)
    processes = FakeProcesses()

    code = inspect.main(processes=processes, debugger=FakeDebugger(), local_app_data=tmp_path)

    written = json.loads((tmp_path / "Dongleless" / "connect-inspection.json").read_text(encoding="utf-8"))
    assert code == 0
    assert written["installed"] is True
    assert written["cdp"] == "unavailable"
    assert processes.closes == 0 and processes.starts == 0


def test_main_fails_without_local_app_data(monkeypatch):
    monkeypatch.delenv("LOCALAPPDATA", raising=False)

    assert inspect.main(processes=FakeProcesses(), debugger=FakeDebugger()) == 1


def test_expression_is_read_only():
    for writer in ("setConnectToyMethod", "connectToyType=", "searchToys", "dispatch", "connectToy(", "delete "):
        assert writer not in inspect.INSPECT_EXPRESSION


def asar(header):
    text = json.dumps(header).encode()
    padded = text + b"\0" * (-len(text) % 4)
    return struct.pack("<IIII", 4, len(padded) + 8, len(padded) + 4, len(text)) + padded


def test_serial_hints_include_files_inside_app_asar(tmp_path):
    folder = install_connect(tmp_path)
    header = {
        "files": {
            "node_modules": {"files": {"serialport": {"files": {"package.json": {"size": 2, "offset": "0"}}}}},
            "index.js": {"size": 1, "offset": "2"},
        }
    }
    (folder / "resources").mkdir()
    (folder / "resources" / "app.asar").write_bytes(asar(header) + b"{}x")

    report = inspect.inspect_connect(FakeProcesses(), FakeDebugger(), tmp_path)

    assert report["serial_hints"] == ["app.asar/node_modules/serialport/package.json"]


def test_an_electron_older_than_fuses_is_still_reported_as_electron(tmp_path):
    folder = install_connect(tmp_path, b"MZ no sentinel")
    (folder / "LICENSE.electron.txt").write_bytes(b"")

    report = inspect.inspect_connect(FakeProcesses(), FakeDebugger(), tmp_path)

    assert report["electron"] == "Electron without fuses"
