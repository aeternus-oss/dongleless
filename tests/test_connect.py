import base64
import hashlib
import json
import shutil
import socketserver
import struct
import subprocess
import threading

import pytest

from dongleless.connect import (
    DONGLE_IDENTITY,
    READ_TOY_STATE,
    REPAIR_BLUETOOTH,
    UNLOCK_DONGLE_UI,
    CdpDebugger,
    ConnectController,
    ConnectProcess,
    DebuggerError,
    WindowsConnectProcesses,
)
from dongleless.winprocess import ProcessInfo

# Verbatim from requirement S4.
SWITCH_TO_BLUETOOTH = 'hy.toy.connectToyType="bluetooth";hy.toy.setConnectToyMethod("bluetooth")'


class FakeProcesses:
    def __init__(self, *running, installed=True):
        self.installed = installed
        self.processes = list(running)
        self.closes = 0
        self.started_ports = []

    def is_installed(self):
        return self.installed

    def running(self):
        return list(self.processes)

    def close(self):
        self.closes += 1
        self.processes = []

    def start(self, debugging_port):
        self.started_ports.append(debugging_port)
        self.processes = [ConnectProcess(pid=100 + len(self.started_ports), debugging_port=debugging_port)]


class FakeDebugger:
    """A Connect window holding `hy.toy`, reachable once `answering` is true."""

    def __init__(
        self,
        dongle_connected=True,
        connect_type="usb",
        answering=True,
        pages=("main",),
        toy_page="main",
        unlock_answer=True,
    ):
        self.dongle_connected = dongle_connected
        self.unlock_answer = unlock_answer
        self.connect_type = connect_type
        self.answering = answering
        self.page_names = list(pages)
        self.toy_page = toy_page
        self.repaired = False
        self.ports = []
        self.evaluated = []

    def pages(self, port):
        self.ports.append(port)
        if not self.answering:
            raise DebuggerError("connection refused")
        return list(self.page_names)

    def evaluate(self, port, page, expression):
        self.evaluated.append((page, expression))
        if expression == SWITCH_TO_BLUETOOTH:
            self.connect_type = "bluetooth"
            return None
        if expression == REPAIR_BLUETOOTH:
            self.repaired = True
            return True
        if expression == UNLOCK_DONGLE_UI:
            if self.unlock_answer:
                self.dongle_connected = True
            return self.unlock_answer
        if page != self.toy_page:
            return None
        return [self.dongle_connected, self.connect_type, self.repaired]

    def switches(self):
        return [page for page, expression in self.evaluated if expression == SWITCH_TO_BLUETOOTH]

    def unlocks(self):
        return [page for page, expression in self.evaluated if expression == UNLOCK_DONGLE_UI]


def attached(pid=1, port=50123):
    return ConnectProcess(pid=pid, debugging_port=port)


def opened_from_shortcut(pid=1):
    return ConnectProcess(pid=pid, debugging_port=None)


def test_connect_without_the_debugging_port_is_closed_and_started_with_a_random_free_one():
    processes = FakeProcesses(opened_from_shortcut())

    state = ConnectController(processes, debugger=None).tick()

    assert state == "waiting"
    assert processes.closes == 1
    assert len(processes.started_ports) == 1
    assert 1024 <= processes.started_ports[0] <= 65535


def test_missing_connect_is_reported_and_nothing_is_started():
    processes = FakeProcesses(installed=False)

    assert ConnectController(processes, debugger=None).tick() == "not_installed"
    assert processes.started_ports == []


def test_connect_that_is_not_running_is_not_started():
    processes = FakeProcesses()

    assert ConnectController(processes, debugger=None).tick() == "waiting"
    assert processes.started_ports == []


def test_unlocked_connect_is_switched_to_bluetooth_over_its_own_port():
    debugger = FakeDebugger(connect_type="usb")
    controller = ConnectController(FakeProcesses(attached(port=50123)), debugger)

    assert controller.tick() == "ready"
    assert debugger.switches() == ["main"]
    assert set(debugger.ports) == {50123}


@pytest.mark.parametrize("dongle_connected", [False, None])
def test_connect_without_a_dongle_is_unlocked_and_becomes_ready(dongle_connected):
    debugger = FakeDebugger(dongle_connected=dongle_connected)
    controller = ConnectController(FakeProcesses(attached()), debugger)

    assert controller.tick() == "ready"
    assert debugger.unlocks() == ["main"]
    assert debugger.switches() == ["main"]


def test_the_unlock_runs_before_the_switch_and_the_repair():
    debugger = FakeDebugger()
    ConnectController(FakeProcesses(attached()), debugger).tick()

    writes = [expression for _, expression in debugger.evaluated if expression != READ_TOY_STATE]
    assert writes == [UNLOCK_DONGLE_UI, SWITCH_TO_BLUETOOTH, REPAIR_BLUETOOTH]


def test_the_unlock_runs_once_per_tick():
    debugger = FakeDebugger(pages=("splash", "main", "other"), toy_page="main")
    controller = ConnectController(FakeProcesses(attached()), debugger)

    for expected in (1, 2, 3):
        assert controller.tick() == "ready"
        assert len(debugger.unlocks()) == expected


def test_a_connect_whose_features_are_missing_waits_then_errors_without_writing():
    clock = FakeClock()
    debugger = FakeDebugger(dongle_connected=False, unlock_answer=False)
    controller = ConnectController(FakeProcesses(attached()), debugger, clock=clock)

    assert controller.tick() == "waiting"
    clock.now = 59.0
    assert controller.tick() == "waiting"
    clock.now = 60.0
    assert controller.tick() == "error"
    assert debugger.switches() == []
    assert REPAIR_BLUETOOTH not in [expression for _, expression in debugger.evaluated]


def test_the_unlock_expression_is_a_fixed_string():
    assert isinstance(UNLOCK_DONGLE_UI, str)
    assert "${" not in UNLOCK_DONGLE_UI
    assert "`" not in UNLOCK_DONGLE_UI
    assert DONGLE_IDENTITY == "D:107:AABBCCDDEEFF;"
    assert DONGLE_IDENTITY in UNLOCK_DONGLE_UI


def test_connect_already_on_bluetooth_is_left_alone_and_switched_again_if_it_changes():
    debugger = FakeDebugger(connect_type="bluetooth")
    controller = ConnectController(FakeProcesses(attached()), debugger)

    assert controller.tick() == "ready"
    assert debugger.switches() == []

    debugger.connect_type = "usb"

    assert controller.tick() == "ready"
    assert debugger.switches() == ["main"]


def test_bluetooth_gaps_are_repaired_once_even_if_connect_was_already_on_bluetooth():
    debugger = FakeDebugger(connect_type="bluetooth")
    controller = ConnectController(FakeProcesses(attached()), debugger)

    controller.tick()
    controller.tick()

    repairs = [page for page, expression in debugger.evaluated if expression == REPAIR_BLUETOOTH]
    assert repairs == ["main"]


def test_only_the_window_holding_the_toy_state_is_switched():
    debugger = FakeDebugger(pages=("splash", "main"), toy_page="main")
    controller = ConnectController(FakeProcesses(attached()), debugger)

    assert controller.tick() == "ready"
    assert debugger.switches() == ["main"]


def test_an_already_attached_connect_is_preferred_over_a_second_instance():
    processes = FakeProcesses(opened_from_shortcut(pid=2), attached(pid=1))

    assert ConnectController(processes, FakeDebugger()).tick() == "ready"
    assert processes.closes == 0


class FakeClock:
    def __init__(self):
        self.now = 0.0

    def __call__(self):
        return self.now


def test_a_port_that_never_answers_is_an_error_after_the_startup_time_without_another_restart():
    clock = FakeClock()
    processes = FakeProcesses(opened_from_shortcut())
    controller = ConnectController(processes, FakeDebugger(answering=False), clock=clock)

    assert controller.tick() == "waiting"
    assert controller.tick() == "waiting"
    clock.now = 59.0
    assert controller.tick() == "waiting"
    clock.now = 60.0
    assert controller.tick() == "error"
    assert processes.closes == 1
    assert len(processes.started_ports) == 1


def test_connect_restarting_itself_without_the_port_is_not_restarted_again():
    clock = FakeClock()
    processes = FakeProcesses(opened_from_shortcut())
    controller = ConnectController(processes, FakeDebugger(answering=False), clock=clock)
    controller.tick()

    processes.processes = []
    assert controller.tick() == "waiting"
    clock.now = 1.0
    processes.processes = [opened_from_shortcut(pid=7)]

    assert controller.tick() == "error"
    assert processes.closes == 1


def test_connect_opened_again_after_being_closed_is_a_new_launch():
    clock = FakeClock()
    processes = FakeProcesses(opened_from_shortcut())
    controller = ConnectController(processes, FakeDebugger(answering=False), clock=clock)
    controller.tick()

    processes.processes = []
    controller.tick()
    clock.now = 5.0
    controller.tick()
    processes.processes = [opened_from_shortcut(pid=7)]

    assert controller.tick() == "waiting"
    assert processes.closes == 2


def test_relaunch_after_a_working_session_such_as_an_update_is_restarted_once():
    processes = FakeProcesses(opened_from_shortcut())
    controller = ConnectController(processes, FakeDebugger())
    controller.tick()
    assert controller.tick() == "ready"

    processes.processes = [opened_from_shortcut(pid=7)]

    assert controller.tick() == "waiting"
    assert processes.closes == 2


def test_a_window_that_never_exposes_the_toy_state_becomes_an_error():
    clock = FakeClock()
    controller = ConnectController(FakeProcesses(attached()), FakeDebugger(toy_page="none"), clock=clock)

    assert controller.tick() == "waiting"
    clock.now = 60.0

    assert controller.tick() == "error"


def test_the_startup_time_starts_over_for_a_new_connect_process():
    clock = FakeClock()
    processes = FakeProcesses(attached(pid=1))
    controller = ConnectController(processes, FakeDebugger(answering=False), clock=clock)
    controller.tick()

    clock.now = 100.0
    processes.processes = [attached(pid=2)]

    assert controller.tick() == "waiting"


@pytest.mark.parametrize("failing", ["running", "close", "start"])
def test_a_failing_process_operation_is_reported_as_an_error(failing):
    processes = FakeProcesses(opened_from_shortcut())

    def refuse(*_):
        raise PermissionError("access denied")

    setattr(processes, failing, refuse)

    assert ConnectController(processes, FakeDebugger()).tick() == "error"


def test_a_connect_that_cannot_be_closed_is_not_retried():
    processes = FakeProcesses(opened_from_shortcut())
    attempts = []

    def refuse():
        attempts.append(1)
        raise PermissionError("access denied")

    processes.close = refuse
    controller = ConnectController(processes, FakeDebugger())
    controller.tick()

    assert controller.tick() == "error"
    assert len(attempts) == 1


def test_close_closes_connect():
    processes = FakeProcesses(attached())

    ConnectController(processes, FakeDebugger()).close()

    assert processes.closes == 1


def test_close_logs_instead_of_raising_so_quit_can_finish(caplog):
    processes = FakeProcesses(attached())

    def refuse():
        raise PermissionError("access denied")

    processes.close = refuse

    ConnectController(processes, FakeDebugger()).close()

    assert "access denied" in caplog.text


class FakeSystem:
    """Stands in for `winprocess.WindowsProcessApi`."""

    def __init__(self, *processes):
        self.processes = {process.pid: process for process in processes}

    def list_processes(self):
        return [ProcessInfo(process.pid, process.name) for process in self.processes.values()]

    def image_path(self, pid):
        process = self.processes.get(pid)
        return None if process is None or process.denied else process.path

    def command_line(self, pid):
        process = self.processes.get(pid)
        return None if process is None or process.denied or process.gone else [process.path, *process.arguments]

    def kill(self, pid):
        process = self.processes[pid]
        if process.kill_denied:
            raise OSError("access denied")
        if process.gone:
            return False
        process.killed = True
        return True

    def wait_gone(self, pids, timeout):
        self.waited = (list(pids), timeout)
        return [pid for pid in pids if not self.processes[pid].dies]


class FakeProcess:
    def __init__(self, pid, exe, *arguments, name="Lovense_Connect.exe", dies=True):
        self.pid = pid
        self.name = name
        self.path = str(exe)
        self.arguments = list(arguments)
        self.dies = dies
        self.killed = False
        self.denied = False
        self.gone = False
        self.kill_denied = False


@pytest.fixture
def installed(tmp_path):
    """A per-user install under a profile with spaces and non-ASCII characters."""
    local_app_data = tmp_path / "Jos\u00e9 \u00d1u\u00f1ez" / "App Data" / "Local"
    exe = local_app_data / "Lovense" / "Connect" / "Lovense_Connect.exe"
    exe.parent.mkdir(parents=True)
    exe.touch()
    return local_app_data, exe


def test_connect_is_found_only_at_its_per_user_path(installed, tmp_path):
    local_app_data, _ = installed
    processes = WindowsConnectProcesses(local_app_data, system=FakeSystem())

    assert processes.is_installed()
    assert not WindowsConnectProcesses(tmp_path / "elsewhere", system=FakeSystem()).is_installed()


def test_only_the_main_processes_of_the_installed_connect_are_listed_with_their_port(installed):
    local_app_data, exe = installed
    system = FakeSystem(
        FakeProcess(1, str(exe).upper()),
        FakeProcess(2, exe, "--remote-debugging-port=50123"),
        FakeProcess(3, exe, "--type=renderer", "--remote-debugging-port=50123"),
        FakeProcess(4, "C:/Other/Lovense_Connect.exe"),
        FakeProcess(5, exe, name="explorer.exe"),
    )

    running = WindowsConnectProcesses(local_app_data, system=system).running()

    assert running == [ConnectProcess(1, None), ConnectProcess(2, 50123)]


def test_a_process_that_exits_while_being_listed_is_skipped(installed):
    local_app_data, exe = installed
    gone = FakeProcess(1, exe)
    gone.gone = True

    assert WindowsConnectProcesses(local_app_data, system=FakeSystem(gone)).running() == []


def test_only_the_main_process_reports_the_debugging_port(installed):
    local_app_data, exe = installed
    system = FakeSystem(
        FakeProcess(10, exe, "--remote-debugging-port=9333"),
        FakeProcess(11, exe, "--type=gpu-process", "--remote-debugging-port=9333"),
        FakeProcess(12, exe, "--type=utility"),
    )

    assert WindowsConnectProcesses(local_app_data, system=system).running() == [ConnectProcess(10, 9333)]


def test_processes_whose_path_or_command_line_is_denied_are_skipped(installed):
    local_app_data, exe = installed
    hidden_path, hidden_arguments = FakeProcess(1, exe), FakeProcess(2, exe, "--remote-debugging-port=1")
    hidden_path.denied = True
    hidden_arguments.gone = True
    visible = FakeProcess(3, exe, "--remote-debugging-port=50123")

    running = WindowsConnectProcesses(local_app_data, system=FakeSystem(hidden_path, hidden_arguments, visible)).running()

    assert running == [ConnectProcess(3, 50123)]


def test_closing_skips_processes_that_already_exited_and_waits_for_the_rest(installed):
    local_app_data, exe = installed
    gone, main = FakeProcess(1, exe), FakeProcess(2, exe)
    gone.gone = True
    system = FakeSystem(gone, main)

    WindowsConnectProcesses(local_app_data, system=system).close()

    assert main.killed
    assert system.waited[0] == [2]


def test_closing_kills_every_connect_process_including_its_helpers(installed):
    local_app_data, exe = installed
    main, helper = FakeProcess(1, exe), FakeProcess(2, exe, "--type=gpu-process")
    other = FakeProcess(3, exe, name="explorer.exe")

    WindowsConnectProcesses(local_app_data, system=FakeSystem(main, helper, other)).close()

    assert (main.killed, helper.killed, other.killed) == (True, True, False)


@pytest.mark.parametrize("outcome", ["survives", "denied"])
def test_a_connect_that_will_not_close_raises_an_os_error(installed, outcome):
    local_app_data, exe = installed
    stubborn = FakeProcess(1, exe, dies=False)
    stubborn.kill_denied = outcome == "denied"

    with pytest.raises(OSError):
        WindowsConnectProcesses(local_app_data, system=FakeSystem(stubborn)).close()


def test_connect_is_started_with_the_port_as_a_separate_argument(installed):
    local_app_data, exe = installed
    calls = []
    processes = WindowsConnectProcesses(
        local_app_data, system=FakeSystem(), popen=lambda command, **options: calls.append((command, options))
    )

    processes.start(50123)

    command, options = calls[0]
    assert command == [str(exe), "--remote-debugging-port=50123"]
    assert options["cwd"] == str(exe.parent)


class FakeDevTools(socketserver.ThreadingTCPServer):
    """Speaks just enough of Chromium's debugging protocol."""

    daemon_threads = True

    def __init__(self, result):
        super().__init__(("127.0.0.1", 0), DevToolsHandler)
        self.result = result
        self.requests = []


class DevToolsHandler(socketserver.StreamRequestHandler):
    def handle(self):
        path = self.rfile.readline().split()[1].decode()
        headers = {}
        while (line := self.rfile.readline().strip()) != b"":
            name, _, value = line.decode().partition(":")
            headers[name.lower()] = value.strip()
        if path == "/json/list":
            self.list_targets()
        else:
            self.serve_socket(path, headers["sec-websocket-key"])

    def list_targets(self):
        url = "ws://localhost:1/devtools/page/"
        body = json.dumps(
            [
                {"type": "service_worker", "webSocketDebuggerUrl": url + "worker"},
                {"type": "page", "webSocketDebuggerUrl": url + "main"},
            ]
        ).encode()
        self.wfile.write(b"HTTP/1.1 200 OK\r\nContent-Length: %d\r\n\r\n" % len(body) + body)

    def serve_socket(self, path, key):
        accept = base64.b64encode(hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest())
        self.wfile.write(b"HTTP/1.1 101 Switching\r\nUpgrade: websocket\r\nSec-WebSocket-Accept: " + accept + b"\r\n\r\n")
        _, second = self.rfile.read(2)
        length = second & 0x7F
        if length == 126:
            (length,) = struct.unpack(">H", self.rfile.read(2))
        mask = self.rfile.read(4)
        payload = bytes(byte ^ mask[i % 4] for i, byte in enumerate(self.rfile.read(length)))
        self.server.requests.append((path, json.loads(payload)))
        self.send_message({"method": "Some.event"})
        self.send_message({"id": 1, "result": self.server.result})

    def send_message(self, message):
        data = json.dumps(message).encode()
        header = bytes([0x81, len(data)]) if len(data) < 126 else b"\x81\x7e" + struct.pack(">H", len(data))
        self.wfile.write(header + data)


@pytest.fixture
def devtools():
    servers = []

    def serve(result):
        server = FakeDevTools(result)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        servers.append(server)
        return server, server.server_address[1]

    yield serve
    for server in servers:
        server.shutdown()
        server.server_close()


@pytest.mark.parametrize("value", [[True, "usb"], [True, "x" * 200]])
def test_an_expression_is_evaluated_in_a_window_over_the_debugging_port(devtools, value):
    server, port = devtools({"result": {"type": "object", "value": value}})
    debugger = CdpDebugger()

    pages = debugger.pages(port)
    result = debugger.evaluate(port, pages[0], SWITCH_TO_BLUETOOTH)

    assert len(pages) == 1
    assert result == value
    path, request = server.requests[0]
    assert path == "/devtools/page/main"
    assert request["method"] == "Runtime.evaluate"
    assert request["params"] == {"expression": SWITCH_TO_BLUETOOTH, "returnByValue": True}


def test_an_expression_the_page_rejects_is_a_debugger_error(devtools):
    _, port = devtools({"result": {"type": "object"}, "exceptionDetails": {"text": "Uncaught"}})

    with pytest.raises(DebuggerError):
        CdpDebugger().evaluate(port, "/devtools/page/main", "boom")


def test_a_port_nobody_listens_on_is_a_debugger_error():
    with socketserver.TCPServer(("127.0.0.1", 0), socketserver.BaseRequestHandler) as closed:
        port = closed.server_address[1]

    with pytest.raises(DebuggerError):
        CdpDebugger().pages(port)
    with pytest.raises(DebuggerError):
        CdpDebugger().evaluate(port, "/devtools/page/main", "1")


FAKE_PAGE = """
var hidden=[{style:{}},{style:{}}];
var document={querySelectorAll:function(selector){return selector===".dongleUpdate"?hidden:[]}};
var hy=%s;
var first=%s;
var second=%s;
console.log(JSON.stringify({
  first:first,second:second,
  dongleConnect:hy&&hy.toy?hy.toy.dongleConnect:null,
  version:hy&&hy.toy&&hy.toy.getDongleVersion?hy.toy.getDongleVersion():null,
  hidden:hidden.map(function(e){return e.style.display})
}));
"""

CONNECT_WITHOUT_DONGLE = (
    "{toy:{dongleConnect:false,serialPort:{version:null},setConnectToyMethod:function(){},"
    "getDongleVersion:function(){return this.serialPort.version}}}"
)


def run_in_fake_page(hy):
    node = shutil.which("node")
    script = FAKE_PAGE % (hy, UNLOCK_DONGLE_UI, UNLOCK_DONGLE_UI)
    completed = subprocess.run([node, "-e", script], capture_output=True, text=True, check=True, timeout=30)
    return json.loads(completed.stdout)


needs_node = pytest.mark.skipif(shutil.which("node") is None, reason="needs node to run the page expression")


@needs_node
def test_the_unlock_gives_connect_a_dongle_identity_and_hides_the_overlay():
    page = run_in_fake_page(CONNECT_WITHOUT_DONGLE)

    assert page["first"] is True
    assert page["second"] is True
    assert page["dongleConnect"] is True
    assert page["version"].split(";")[0] == "D:107:AABBCCDDEEFF"
    assert page["hidden"] == ["none", "none"]


@needs_node
def test_the_unlock_keeps_a_real_dongle_version():
    page = run_in_fake_page(CONNECT_WITHOUT_DONGLE.replace("version:null", 'version:"D:200:REAL;"'))

    assert page["version"] == "D:200:REAL;"


@needs_node
@pytest.mark.parametrize(
    "hy",
    ["undefined", "{}", "{toy:{serialPort:{}}}", "{toy:{setConnectToyMethod:function(){}}}"],
)
def test_the_unlock_reports_false_and_writes_nothing_without_the_features(hy):
    page = run_in_fake_page(hy)

    assert page["first"] is False
    assert page["hidden"] == [None, None]
    assert page.get("dongleConnect") in (None, False)
