import json
import logging
import subprocess
from contextlib import contextmanager

import pytest

from dongleless import ports

PORTS_CLASS = "{4d36e978-e325-11ce-bfc1-08002be10318}"
COM0COM_CLASS = "{df799e12-3c56-421b-b298-b6d3642bc878}"


@pytest.fixture(autouse=True)
def waits(monkeypatch):
    seconds = []
    monkeypatch.setattr(ports.time, "sleep", seconds.append)
    return seconds


class FakeSystem:
    def __init__(self, busy=(), pairs=None):
        self.existing = dict(pairs or {})
        self.busy = set(busy)
        self.classes = {f"COM0COM\\PORT\\CNCA{n}": COM0COM_CLASS for n in self.existing}
        self.changes = []
        self.problem = False
        self.problem_after_create = False

    def installed(self):
        return True

    def pairs(self):
        return dict(self.existing)

    def busy_names(self):
        return self.busy | {name for pair in self.existing.values() for name in pair}

    def create_pair(self, pair):
        index = next(n for n in range(100) if n not in self.existing)
        self.existing[index] = pair
        self.classes[f"COM0COM\\PORT\\CNCA{index}"] = COM0COM_CLASS
        self.changes.append(("create", pair))
        self.problem = self.problem_after_create

    def remove_pair(self, index):
        del self.existing[index]
        self.changes.append(("remove", index))

    def class_of(self, instance_id):
        return self.classes.get(instance_id)

    def move_to_ports_class(self, instance_id):
        self.classes[instance_id] = PORTS_CLASS
        self.changes.append(("move", instance_id))

    def has_problem(self):
        return self.problem

    def listed_ports(self):
        return {
            pair.connect_side
            for n, pair in self.existing.items()
            if self.classes[f"COM0COM\\PORT\\CNCA{n}"] == PORTS_CLASS
        }

    def active_ports(self):
        return {name for pair in self.existing.values() for name in pair}


@pytest.fixture(autouse=True)
def program_data(tmp_path, monkeypatch):
    folder = tmp_path / "Program Data é ñ"
    monkeypatch.setenv("PROGRAMDATA", str(folder))
    return folder


def test_install_creates_a_pair_and_moves_the_connect_side_to_ports():
    system = FakeSystem()

    pair = ports.install(system=system)

    assert pair == ports.PortPair("COM10", "COM11")
    assert system.listed_ports() == {"COM10"}
    assert system.changes[-1] == ("move", "COM0COM\\PORT\\CNCA0")
    assert ports.load() == pair


def test_install_skips_com_numbers_already_taken():
    system = FakeSystem(busy={"COM10", "COM12"})

    assert ports.install(system=system) == ports.PortPair("COM11", "COM13")


def test_running_install_twice_changes_nothing():
    system = FakeSystem()
    first = ports.install(system=system)
    system.changes.clear()

    assert ports.install(system=system) == first
    assert system.changes == []


def test_install_leaves_an_existing_com0com_pair_alone():
    system = FakeSystem(pairs={0: ports.PortPair("COM10", "COM11")})

    pair = ports.install(system=system)

    assert pair == ports.PortPair("COM12", "COM13")
    assert system.existing[0] == ports.PortPair("COM10", "COM11")
    assert system.class_of("COM0COM\\PORT\\CNCA0") == COM0COM_CLASS


def test_install_finishes_an_interrupted_run_without_a_second_pair():
    system = FakeSystem()
    pair = ports.install(system=system)
    system.classes["COM0COM\\PORT\\CNCA0"] = COM0COM_CLASS

    assert ports.install(system=system) == pair
    assert list(system.existing) == [0]
    assert system.listed_ports() == {pair.connect_side}


def test_install_reports_a_blocked_driver_without_creating_a_pair():
    system = FakeSystem()
    system.problem = True

    with pytest.raises(ports.DriverBlockedError) as error:
        ports.install(system=system)

    assert system.changes == []
    assert "blocked" in str(error.value)
    assert "secure boot" not in str(error.value).lower()
    assert "test signing" not in str(error.value).lower()


def test_install_records_the_pair_when_windows_blocks_it_on_creation():
    system = FakeSystem()
    system.problem_after_create = True

    with pytest.raises(ports.DriverBlockedError):
        ports.install(system=system)

    assert ports.load() == ports.PortPair("COM10", "COM11")


def test_status_is_ok_after_install():
    system = FakeSystem()
    ports.install(system=system)

    assert ports.status(system=system) == "ok"


def test_status_is_missing_before_install():
    assert ports.status(system=FakeSystem()) == "missing"


def test_status_is_missing_when_the_connect_side_left_the_ports_class():
    system = FakeSystem()
    ports.install(system=system)
    system.classes["COM0COM\\PORT\\CNCA0"] = COM0COM_CLASS

    assert ports.status(system=system) == "missing"


def test_status_is_blocked_when_a_com0com_device_has_a_problem():
    system = FakeSystem()
    ports.install(system=system)
    system.problem = True

    assert ports.status(system=system) == "blocked"


def test_uninstall_removes_only_the_pair_it_created(program_data):
    other = ports.PortPair("COM3", "COM4")
    system = FakeSystem(pairs={0: other})
    ports.install(system=system)

    ports.uninstall(system=system)

    assert system.existing == {0: other}
    assert ports.load() is None
    assert not (program_data / "Dongleless").exists()


def test_uninstall_without_a_recorded_pair_removes_nothing():
    system = FakeSystem(pairs={0: ports.PortPair("COM10", "COM11")})

    ports.uninstall(system=system)

    assert system.changes == []


def test_uninstall_forgets_the_pair_when_com0com_is_already_gone():
    system = FakeSystem()
    ports.install(system=system)
    system.installed = lambda: False
    system.changes.clear()

    ports.uninstall(system=system)

    assert system.changes == []
    assert ports.load() is None


def test_uninstall_keeps_the_record_when_the_pair_survives():
    system = FakeSystem()
    ports.install(system=system)
    system.remove_pair = lambda index: None

    with pytest.raises(ports.SetupError):
        ports.uninstall(system=system)

    assert ports.load() is not None


def test_a_damaged_record_reads_as_no_pair(program_data):
    (program_data / "Dongleless").mkdir(parents=True)
    (program_data / "Dongleless" / "ports.json").write_text("{", encoding="utf-8")

    assert ports.load() is None


@pytest.mark.parametrize(
    ("command", "expected_pairs"), [("install", 1), ("uninstall", 0)]
)
def test_command_line_runs_the_step(command, expected_pairs):
    system = FakeSystem()
    if command == "uninstall":
        ports.install(system=system)

    assert ports.main([command], system=system) == 0
    assert len(system.existing) == expected_pairs


def test_command_line_explains_a_blocked_driver(capsys):
    system = FakeSystem()
    system.problem = True

    assert ports.main(["install"], system=system) == 3
    assert "blocked" in capsys.readouterr().err


SETUPC_LIST = """
       CNCA0 PortName=-
       CNCB0 PortName=-
       CNCA1 PortName=COM10,EmuBR=yes
       CNCB1 PortName=COM11
       CNCA2 PortName=COM#,RealPortName=COM5
       CNCB2 PortName=COM6
ComDB: COM10 - logged as "in use"
"""


class FakeRunner:
    def __init__(self, stdout="", returncode=0):
        self.stdout = stdout
        self.returncode = returncode
        self.calls = []

    def __call__(self, args, **options):
        self.calls.append((args, options))
        return subprocess.CompletedProcess(args, self.returncode, self.stdout, "")


@pytest.fixture
def setupc(tmp_path, monkeypatch):
    folder = tmp_path / "Program Files (x86)" / "com0com"
    folder.mkdir(parents=True)
    (folder / "setupc.exe").write_bytes(b"")
    monkeypatch.setenv("ProgramFiles(x86)", str(folder.parent))
    monkeypatch.setenv("ProgramFiles", str(tmp_path / "Program Files"))
    monkeypatch.setenv("SystemRoot", str(tmp_path / "Windows"))
    return folder / "setupc.exe"


def test_setupc_list_is_read_from_the_com0com_folder(setupc):
    run = FakeRunner(SETUPC_LIST)

    pairs = ports.WindowsSystem(run=run).pairs()

    assert pairs == {
        0: ports.PortPair("-", "-"),
        1: ports.PortPair("COM10", "COM11"),
        2: ports.PortPair("COM5", "COM6"),
    }
    args, options = run.calls[0]
    assert args == [str(setupc), "--silent", "list"]
    assert options["cwd"] == setupc.parent


def test_setupc_busy_names_are_collected(setupc):
    run = FakeRunner("       COM1\n       COM3\n       COM10\n")

    assert ports.WindowsSystem(run=run).busy_names() == {"COM1", "COM3", "COM10"}
    assert run.calls[0][0][1:] == ["--silent", "busynames", "COM?*"]


def test_setupc_creates_and_removes_pairs(setupc):
    run = FakeRunner()
    system = ports.WindowsSystem(run=run)

    system.create_pair(ports.PortPair("COM10", "COM11"))
    system.remove_pair(1)

    assert [args[1:] for args, _ in run.calls] == [
        ["--silent", "install", "PortName=COM10", "PortName=COM11"],
        ["--silent", "remove", "1"],
    ]


def test_a_failing_setupc_is_an_error(setupc):
    with pytest.raises(ports.SetupError):
        ports.WindowsSystem(run=FakeRunner(returncode=1)).pairs()


def test_missing_com0com_is_an_error(tmp_path, monkeypatch):
    monkeypatch.setenv("ProgramFiles(x86)", str(tmp_path))
    monkeypatch.setenv("ProgramFiles", str(tmp_path))
    system = ports.WindowsSystem(run=FakeRunner())

    assert not system.installed()
    with pytest.raises(ports.SetupError):
        system.pairs()


@pytest.mark.parametrize("returncode", [0, 3010])
def test_moving_to_the_ports_class_restarts_the_device(setupc, returncode):
    run = FakeRunner(returncode=returncode)
    moved = []
    system = ports.WindowsSystem(run=run, set_class=lambda *call: moved.append(call))

    system.move_to_ports_class("COM0COM\\PORT\\CNCA1")

    assert moved == [("COM0COM\\PORT\\CNCA1", PORTS_CLASS)]
    args = run.calls[0][0]
    assert args[0].endswith("pnputil.exe")
    assert args[1:] == ["/restart-device", "COM0COM\\PORT\\CNCA1"]


class FakeRegistry:
    HKEY_LOCAL_MACHINE = ""

    def __init__(self, keys):
        self.keys = keys

    @contextmanager
    def OpenKey(self, parent, path):
        full = f"{parent}\\{path}" if parent else path
        if not any(key == full or key.startswith(full + "\\") for key in self.keys):
            raise FileNotFoundError(full)
        yield full

    def EnumKey(self, key, index):
        prefix = key + "\\"
        names = sorted(
            {k[len(prefix) :].split("\\")[0] for k in self.keys if k.startswith(prefix)}
        )
        if index >= len(names):
            raise OSError
        return names[index]

    def EnumValue(self, key, index):
        values = list(self.keys.get(key, {}).items())
        if index >= len(values):
            raise OSError
        return (*values[index], 1)

    def QueryValueEx(self, key, name):
        if name not in self.keys.get(key, {}):
            raise FileNotFoundError(name)
        return self.keys[key][name], 1


ENUM = "SYSTEM\\CurrentControlSet\\Enum"
REGISTRY = FakeRegistry(
    {
        f"{ENUM}\\ROOT\\SYSTEM\\0000": {"HardwareID": ["root\\com0com"]},
        f"{ENUM}\\ROOT\\SYSTEM\\0001": {"HardwareID": ["root\\other"]},
        f"{ENUM}\\COM0COM\\PORT\\CNCA0": {"ClassGUID": COM0COM_CLASS},
        "HARDWARE\\DEVICEMAP\\SERIALCOMM": {"\\Device\\com0com20": "COM11"},
    }
)


@pytest.mark.parametrize(
    ("broken", "expected"),
    [
        (None, False),
        ("ROOT\\SYSTEM\\0000", True),
        ("COM0COM\\PORT\\CNCA0", True),
        ("ROOT\\SYSTEM\\0001", False),
    ],
)
def test_only_com0com_devices_count_as_a_blocked_driver(broken, expected):
    system = ports.WindowsSystem(
        registry=REGISTRY, has_problem_code=lambda device: device == broken
    )

    assert system.has_problem() is expected


def test_device_class_and_active_ports_come_from_the_registry():
    system = ports.WindowsSystem(registry=REGISTRY)

    assert system.class_of("COM0COM\\PORT\\CNCA0") == COM0COM_CLASS
    assert system.class_of("COM0COM\\PORT\\CNCA7") is None
    assert system.active_ports() == {"COM11"}


def test_com0com_in_a_custom_folder_is_found_through_its_registry_key(tmp_path, monkeypatch):
    monkeypatch.delenv("ProgramFiles", raising=False)
    monkeypatch.delenv("ProgramFiles(x86)", raising=False)
    (tmp_path / "setupc.exe").touch()
    registry = FakeRegistry(
        {"SOFTWARE\\WOW6432Node\\com0com": {"Install_Dir": str(tmp_path)}}
    )

    assert ports.WindowsSystem(registry=registry).installed()


class SettlingSystem(FakeSystem):
    """Devices report a problem for the first few reads, as a fresh install does."""

    unsettled_reads = 3

    def has_problem(self):
        self.unsettled_reads -= 1
        return self.unsettled_reads >= 0


def test_install_waits_for_the_devices_to_settle(tmp_path, monkeypatch, waits):
    monkeypatch.setenv("PROGRAMDATA", str(tmp_path))
    system = SettlingSystem()

    pair = ports.install(system=system)

    assert ports.load() == pair
    assert waits == [1, 1, 1]


DRIVER_POLICY_ID = "8F9CB695-5D48-48D6-A329-7202B44607E3"


def citool_output(policy_id=DRIVER_POLICY_ID, enforced=True, options=()):
    policy = {
        "PolicyID": policy_id,
        "BasePolicyID": policy_id,
        "FriendlyName": "Driver policy",
        "Version": 2814751463915520,
        "VersionString": "10.0.0.0",
        "IsSystemPolicy": True,
        "IsSignedPolicy": True,
        "IsOnDisk": False,
        "IsEnforced": enforced,
        "IsAuthorized": True,
        "PolicyOptions": list(options) if isinstance(options, tuple) else options,
    }
    other = dict(policy, PolicyID="d2bda982-ccf6-4344-ac5b-0b44427b6816", IsEnforced=True)
    return json.dumps({"Policies": [other, policy], "OperationResult": 0})


class CitoolRunner:
    def __init__(self, stdout="", returncode=0, error=None, encoding="utf-8"):
        self.stdout = stdout.encode(encoding) if isinstance(stdout, str) else stdout
        self.returncode = returncode
        self.error = error
        self.calls = []

    def __call__(self, args, **options):
        self.calls.append((args, options))
        if self.error is not None:
            raise self.error
        return subprocess.CompletedProcess(args, self.returncode, self.stdout, b"")


@pytest.mark.parametrize(
    ("output", "expected"),
    [
        (citool_output(), "enforced"),
        (citool_output(f"{{{DRIVER_POLICY_ID.lower()}}}"), "enforced"),
        (citool_output(enforced=False), "evaluation"),
        (citool_output(options=["Enabled:Audit Mode"]), "evaluation"),
        (citool_output("0283ac0f-fff1-49ae-ada1-8a933130cad6"), "absent"),
    ],
)
def test_driver_policy_is_read_from_citool(output, expected, monkeypatch, tmp_path):
    monkeypatch.setenv("SystemRoot", str(tmp_path / "Windows"))
    run = CitoolRunner(output)

    assert ports.driver_policy(run=run) == expected
    args, options = run.calls[0]
    assert args == [str(tmp_path / "Windows" / "System32" / "CiTool.exe"), "-lp", "-json"]
    assert options["timeout"] == ports.COMMAND_TIMEOUT_SECONDS


def test_driver_policy_reads_utf16_citool_output():
    run = CitoolRunner("\ufeff" + citool_output(), encoding="utf-16-le")

    assert ports.driver_policy(run=run) == "enforced"


@pytest.mark.parametrize(
    "run",
    [
        CitoolRunner(error=FileNotFoundError("CiTool.exe")),
        CitoolRunner(error=subprocess.TimeoutExpired("CiTool.exe", 120)),
        CitoolRunner(citool_output(), returncode=1),
        CitoolRunner("not json"),
        CitoolRunner('{"Policies": "none"}'),
        CitoolRunner("[]"),
    ],
    ids=["missing", "timeout", "failed", "bad-json", "bad-shape", "not-an-object"],
)
def test_an_unreadable_driver_policy_is_unknown_and_logged(run, caplog):
    with caplog.at_level(logging.WARNING, logger=ports.__name__):
        assert ports.driver_policy(run=run) == "unknown"

    assert "driver policy" in caplog.text.lower()


@pytest.mark.parametrize(
    ("policy", "installed", "problem", "expected"),
    [
        ("enforced", False, False, 3),
        ("enforced", True, True, 3),
        ("enforced", True, False, 0),
        ("evaluation", False, False, 0),
        ("absent", False, False, 0),
        ("unknown", False, False, 0),
    ],
)
def test_check_refuses_only_an_enforced_policy_without_working_com0com(
    policy, installed, problem, expected, capsys
):
    system = FakeSystem()
    system.installed = lambda: installed
    system.problem = problem

    assert ports.main(["check"], system=system, policy=lambda: policy) == expected
    if expected:
        assert "policy" in capsys.readouterr().err.lower()


def test_check_never_creates_or_removes_ports():
    system = FakeSystem()
    system.installed = lambda: False

    ports.main(["check"], system=system, policy=lambda: "enforced")

    assert system.changes == []


def test_status_is_blocked_when_the_policy_keeps_com0com_out():
    system = FakeSystem()
    system.installed = lambda: False

    assert ports.status(system=system, policy=lambda: "enforced") == "blocked"
    assert ports.status(system=system, policy=lambda: "absent") == "missing"


def test_status_reads_the_policy_only_when_com0com_is_missing():
    asked = []

    def policy():
        asked.append(True)
        return "enforced"

    system = FakeSystem()
    ports.install(system=system)

    assert ports.status(system=system, policy=policy) == "ok"
    assert asked == []


@pytest.mark.parametrize(
    ("enforced", "options", "expected"),
    [
        ("true", [], "enforced"),
        ("True", None, "enforced"),
        ("false", [], "evaluation"),
        (True, "Enabled:Audit Mode, Enabled:Unsigned", "evaluation"),
        (1, [], "unknown"),
        (True, 7, "unknown"),
    ],
)
def test_driver_policy_never_reads_an_unexpected_shape_as_not_enforced_silently(
    enforced, options, expected, caplog
):
    run = CitoolRunner(citool_output(enforced=enforced, options=options))

    with caplog.at_level(logging.WARNING, logger=ports.__name__):
        assert ports.driver_policy(run=run) == expected

    assert ("driver policy" in caplog.text.lower()) is (expected == "unknown")


def test_the_tray_retries_a_failed_policy_read_later_and_keeps_a_definite_one():
    answers = iter(["unknown", "enforced"])
    now = [0.0]
    policy = ports.CachedDriverPolicy(read=lambda: next(answers), clock=lambda: now[0])

    assert [policy(), policy()] == ["unknown", "unknown"]
    now[0] = ports.POLICY_RETRY_SECONDS
    assert [policy(), policy()] == ["enforced", "enforced"]
