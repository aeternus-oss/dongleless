"""Create, record and remove the com0com port pair Dongleless serves."""

import argparse
import json
import logging
import os
import re
import subprocess
import sys
import time
from collections.abc import Callable
from pathlib import Path
from typing import Literal, NamedTuple

logger = logging.getLogger(__name__)

PORTS_CLASS = "{4d36e978-e325-11ce-bfc1-08002be10318}"
FIRST_COM_NUMBER = 10
LAST_COM_NUMBER = 255
ENUM_KEY = r"SYSTEM\CurrentControlSet\Enum"
SERIALCOMM_KEY = r"HARDWARE\DEVICEMAP\SERIALCOMM"
RESTART_OK = (0, 3010)
COMMAND_TIMEOUT_SECONDS = 120
POLICY_RETRY_SECONDS = 60
# Windows keeps configuring the devices after com0com's installer has returned.
DRIVER_SETTLE_SECONDS = 60
SETUPC_PORT = re.compile(r"^\s*CNC([AB])(\d+)\s+PortName=([^,\s]+)(.*)$", re.MULTILINE)


class PortPair(NamedTuple):
    connect_side: str
    program_side: str


BLOCKED_MESSAGE = (
    "Windows blocked the com0com driver, so Dongleless cannot use its virtual "
    "ports on this PC."
)
BLOCKED_EXIT_CODE = 3
POLICY_MESSAGE = (
    "Windows enforces a driver policy that keeps out the com0com driver, so "
    "Dongleless cannot use its virtual ports on this PC."
)
DRIVER_POLICY_ID = "8f9cb695-5d48-48d6-a329-7202b44607e3"
AUDIT_MODE_OPTION = "enabled:audit mode"
CREATE_NO_WINDOW = 0x08000000

DriverPolicy = Literal["enforced", "evaluation", "absent", "unknown"]


class SetupError(RuntimeError):
    pass


class DriverBlockedError(SetupError):
    def __init__(self):
        super().__init__(BLOCKED_MESSAGE)


def _state_path() -> Path:
    return Path(os.environ["PROGRAMDATA"]) / "Dongleless" / "ports.json"


def load() -> PortPair | None:
    path = _state_path()
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
        return PortPair(data["connect_side"], data["program_side"])
    except FileNotFoundError:
        return None
    except (ValueError, KeyError, TypeError) as error:
        logger.warning("Ignoring damaged port record %s: %s", path, error)
        return None


def _save(pair: PortPair) -> None:
    path = _state_path()
    path.parent.mkdir(parents=True, exist_ok=True)
    partial = path.with_suffix(".tmp")
    partial.write_text(json.dumps(pair._asdict()), encoding="utf-8")
    os.replace(partial, path)


def _find_index(system, pair: PortPair) -> int | None:
    return next((n for n, found in system.pairs().items() if found == pair), None)


def _free_pair(system) -> PortPair:
    busy = system.busy_names()
    candidates = (f"COM{n}" for n in range(FIRST_COM_NUMBER, LAST_COM_NUMBER + 1))
    free = [name for name in candidates if name not in busy]
    if len(free) < 2:
        raise SetupError("There are no two free COM port numbers on this PC.")
    return PortPair(free[0], free[1])


def _subkeys(registry, key):
    index = 0
    while True:
        try:
            yield registry.EnumKey(key, index)
        except OSError:
            return
        index += 1


def _problem_code_present(instance_id: str) -> bool:
    import ctypes
    from ctypes import wintypes

    cfgmgr = ctypes.WinDLL("cfgmgr32")
    device = wintypes.DWORD()
    if cfgmgr.CM_Locate_DevNodeW(ctypes.byref(device), instance_id, 0):
        return False
    status, problem = wintypes.ULONG(), wintypes.ULONG()
    result = cfgmgr.CM_Get_DevNode_Status(
        ctypes.byref(status), ctypes.byref(problem), device, 0
    )
    has_problem_flag = 0x400
    return result == 0 and bool(status.value & has_problem_flag)


def _set_device_class(instance_id: str, class_guid: str) -> None:
    import ctypes
    from ctypes import wintypes

    class DeviceInfo(ctypes.Structure):
        _fields_ = [
            ("size", wintypes.DWORD),
            ("class_guid", ctypes.c_byte * 16),
            ("instance", wintypes.DWORD),
            ("reserved", ctypes.c_void_p),
        ]

    setupapi = ctypes.WinDLL("setupapi", use_last_error=True)
    setupapi.SetupDiCreateDeviceInfoList.restype = ctypes.c_void_p
    setupapi.SetupDiCreateDeviceInfoList.argtypes = [ctypes.c_void_p] * 2
    setupapi.SetupDiOpenDeviceInfoW.argtypes = [
        ctypes.c_void_p,
        wintypes.LPCWSTR,
        ctypes.c_void_p,
        wintypes.DWORD,
        ctypes.POINTER(DeviceInfo),
    ]
    setupapi.SetupDiSetDeviceRegistryPropertyW.argtypes = [
        ctypes.c_void_p,
        ctypes.POINTER(DeviceInfo),
        wintypes.DWORD,
        ctypes.c_char_p,
        wintypes.DWORD,
    ]
    setupapi.SetupDiDestroyDeviceInfoList.argtypes = [ctypes.c_void_p]

    devices = setupapi.SetupDiCreateDeviceInfoList(None, None)
    if devices == ctypes.c_void_p(-1).value:
        raise ctypes.WinError(ctypes.get_last_error())
    try:
        device = DeviceInfo(size=ctypes.sizeof(DeviceInfo))
        value = (class_guid + "\0").encode("utf-16-le")
        class_guid_property = 8
        if not setupapi.SetupDiOpenDeviceInfoW(
            devices, instance_id, None, 0, ctypes.byref(device)
        ) or not setupapi.SetupDiSetDeviceRegistryPropertyW(
            devices, ctypes.byref(device), class_guid_property, value, len(value)
        ):
            raise ctypes.WinError(ctypes.get_last_error())
    finally:
        setupapi.SetupDiDestroyDeviceInfoList(devices)


class WindowsSystem:
    """The parts of Windows and com0com that port setup touches."""

    def __init__(
        self,
        run=subprocess.run,
        registry=None,
        has_problem_code=_problem_code_present,
        set_class=_set_device_class,
    ):
        self._run = run
        self._winreg = registry
        self._has_problem_code = has_problem_code
        self._set_class = set_class

    @property
    def _registry(self):
        if self._winreg is None:
            import winreg

            self._winreg = winreg
        return self._winreg

    def _setupc_path(self) -> Path | None:
        for folder in self._com0com_folders():
            path = folder / "setupc.exe"
            if path.exists():
                return path
        return None

    def _com0com_folders(self):
        for variable in ("ProgramFiles(x86)", "ProgramFiles"):
            if folder := os.environ.get(variable):
                yield Path(folder) / "com0com"
        # A custom folder is recorded by com0com's 32-bit installer.
        for key in (r"SOFTWARE\WOW6432Node\com0com", r"SOFTWARE\com0com"):
            try:
                folder = self._value(key, "Install_Dir")
            except ImportError:
                return
            if folder:
                yield Path(folder)

    def installed(self) -> bool:
        return self._setupc_path() is not None

    def _command(self, args: list[str], ok=(0,), cwd=None) -> str:
        result = self._run(
            args,
            cwd=cwd,
            capture_output=True,
            text=True,
            errors="replace",
            timeout=COMMAND_TIMEOUT_SECONDS,
        )
        if result.returncode not in ok:
            output = f"{result.stdout}{result.stderr}".strip()
            raise SetupError(
                f"{Path(args[0]).name} failed with code {result.returncode}: {output}"
            )
        return result.stdout

    def _setupc(self, *args: str) -> str:
        path = self._setupc_path()
        if path is None:
            raise SetupError("com0com is not installed.")
        # setupc looks for its driver files in the current directory.
        return self._command([str(path), "--silent", *args], cwd=path.parent)

    def pairs(self) -> dict[int, PortPair]:
        names: dict[int, dict[str, str]] = {}
        for side, index, name, options in SETUPC_PORT.findall(self._setupc("list")):
            real = re.search(r"RealPortName=(COM\d+)", options)
            names.setdefault(int(index), {})[side] = real[1] if real else name
        return {
            index: PortPair(sides["A"], sides["B"])
            for index, sides in names.items()
            if sides.keys() == {"A", "B"}
        }

    def busy_names(self) -> set[str]:
        return set(re.findall(r"\bCOM\d+\b", self._setupc("busynames", "COM?*")))

    def create_pair(self, pair: PortPair) -> None:
        self._setupc(
            "install",
            f"PortName={pair.connect_side}",
            f"PortName={pair.program_side}",
        )

    def remove_pair(self, index: int) -> None:
        self._setupc("remove", str(index))

    def _value(self, key: str, name: str):
        registry = self._registry
        try:
            with registry.OpenKey(registry.HKEY_LOCAL_MACHINE, key) as opened:
                return registry.QueryValueEx(opened, name)[0]
        except FileNotFoundError:
            return None

    def _children(self, key: str) -> list[str]:
        registry = self._registry
        try:
            with registry.OpenKey(registry.HKEY_LOCAL_MACHINE, key) as opened:
                return list(_subkeys(registry, opened))
        except FileNotFoundError:
            return []

    def _instances(self, enumerator: str):
        for device in self._children(rf"{ENUM_KEY}\{enumerator}"):
            for instance in self._children(rf"{ENUM_KEY}\{enumerator}\{device}"):
                yield rf"{enumerator}\{device}\{instance}"

    def _com0com_devices(self):
        yield from self._instances("COM0COM")
        for instance_id in self._instances("ROOT"):
            hardware = self._value(rf"{ENUM_KEY}\{instance_id}", "HardwareID") or []
            if any("com0com" in name.lower() for name in hardware):
                yield instance_id

    def has_problem(self) -> bool:
        return any(map(self._has_problem_code, self._com0com_devices()))

    def class_of(self, instance_id: str) -> str | None:
        return self._value(rf"{ENUM_KEY}\{instance_id}", "ClassGUID")

    def move_to_ports_class(self, instance_id: str) -> None:
        self._set_class(instance_id, PORTS_CLASS)
        pnputil = Path(os.environ["SystemRoot"]) / "System32" / "pnputil.exe"
        self._command([str(pnputil), "/restart-device", instance_id], ok=RESTART_OK)

    def listed_ports(self) -> set[str]:
        """Ports of the Ports class, which is what Lovense Connect enumerates."""
        from serial.tools import list_ports

        return {port.device for port in list_ports.comports()}

    def active_ports(self) -> set[str]:
        registry = self._registry
        names = set()
        try:
            with registry.OpenKey(registry.HKEY_LOCAL_MACHINE, SERIALCOMM_KEY) as key:
                index = 0
                while True:
                    try:
                        names.add(registry.EnumValue(key, index)[1])
                    except OSError:
                        return names
                    index += 1
        except FileNotFoundError:
            return names


def _citool_path() -> str:
    system_root = os.environ.get("SystemRoot")
    if not system_root:
        return "CiTool.exe"
    return str(Path(system_root) / "System32" / "CiTool.exe")


def _decode(output: bytes) -> str:
    if output.startswith((b"\xff\xfe", b"\xfe\xff")) or b"\x00" in output[:4]:
        return output.decode("utf-16", errors="replace").lstrip("\ufeff")
    return output.decode("utf-8-sig", errors="replace")


def _policy_state(policy: dict) -> DriverPolicy:
    enforced = str(policy.get("IsEnforced")).lower()
    options = policy.get("PolicyOptions") or []
    if isinstance(options, str):
        options = options.split(",")
    if enforced not in ("true", "false") or not isinstance(options, list):
        logger.warning("Cannot read the driver policy from CiTool output: %r", policy)
        return "unknown"
    options = {str(option).strip().lower() for option in options}
    if enforced == "true" and AUDIT_MODE_OPTION not in options:
        return "enforced"
    return "evaluation"


def driver_policy(run=subprocess.run) -> DriverPolicy:
    """Whether Windows enforces the code integrity policy that keeps com0com out."""
    try:
        result = run(
            [_citool_path(), "-lp", "-json"],
            capture_output=True,
            timeout=COMMAND_TIMEOUT_SECONDS,
            creationflags=CREATE_NO_WINDOW,
        )
    except (OSError, subprocess.TimeoutExpired) as error:
        logger.warning("Cannot read the driver policy: %s", error)
        return "unknown"
    if result.returncode != 0:
        logger.warning("Cannot read the driver policy: CiTool exited with %s", result.returncode)
        return "unknown"
    try:
        policies = json.loads(_decode(result.stdout))["Policies"]
        for policy in policies:
            if str(policy["PolicyID"]).strip("{}").lower() == DRIVER_POLICY_ID:
                return _policy_state(policy)
    except (ValueError, KeyError, TypeError, AttributeError) as error:
        logger.warning("Cannot read the driver policy from CiTool output: %r", error)
        return "unknown"
    return "absent"


class CachedDriverPolicy:
    """The policy only changes with a restart, so a definite answer is kept.

    A failed read is retried, but not on every poll of the tray.
    """

    def __init__(self, read=driver_policy, clock=time.monotonic):
        self._read = read
        self._clock = clock
        self._state: DriverPolicy = "unknown"
        self._retry_at: float | None = None

    def __call__(self) -> DriverPolicy:
        if self._state == "unknown" and (self._retry_at is None or self._clock() >= self._retry_at):
            self._state = self._read()
            self._retry_at = self._clock() + POLICY_RETRY_SECONDS
        return self._state


_cached_driver_policy = CachedDriverPolicy()


def check(system=None, policy: Callable[[], DriverPolicy] = driver_policy) -> bool:
    """True when com0com can be used, False when the driver policy keeps it out."""
    if policy() != "enforced":
        return True
    system = system or WindowsSystem()
    return system.installed() and not system.has_problem()


def _require_working_driver(system) -> None:
    for _ in range(DRIVER_SETTLE_SECONDS):
        if not system.has_problem():
            return
        time.sleep(1)
    if system.has_problem():
        raise DriverBlockedError


def _create_pair(system, pair: PortPair) -> int:
    _save(pair)
    try:
        system.create_pair(pair)
    except SetupError:
        _require_working_driver(system)
        raise
    _require_working_driver(system)
    index = _find_index(system, pair)
    if index is None:
        raise SetupError(f"com0com did not create the pair {pair[0]} and {pair[1]}.")
    return index


def install(system=None) -> PortPair:
    system = system or WindowsSystem()
    _require_working_driver(system)
    pair = load()
    index = None if pair is None else _find_index(system, pair)
    if index is None:
        pair = _free_pair(system)
        index = _create_pair(system, pair)
    device = f"COM0COM\\PORT\\CNCA{index}"
    moved = (system.class_of(device) or "").lower() == PORTS_CLASS
    if not moved or pair.connect_side not in system.listed_ports():
        system.move_to_ports_class(device)
        _require_working_driver(system)
    return pair


def uninstall(system=None) -> None:
    system = system or WindowsSystem()
    pair = load()
    if pair is None:
        return
    if system.installed():
        index = _find_index(system, pair)
        if index is not None:
            system.remove_pair(index)
            if _find_index(system, pair) is not None:
                raise SetupError(f"com0com did not remove the pair {pair[0]}.")
    path = _state_path()
    path.unlink()
    if not any(path.parent.iterdir()):
        path.parent.rmdir()


def status(
    system=None, policy: Callable[[], DriverPolicy] = _cached_driver_policy
) -> Literal["ok", "blocked", "missing"]:
    system = system or WindowsSystem()
    if system.has_problem():
        return "blocked"
    pair = load()
    if (
        pair is None
        or pair.connect_side not in system.listed_ports()
        or pair.program_side not in system.active_ports()
    ):
        if not system.installed() and policy() == "enforced":
            return "blocked"
        return "missing"
    return "ok"


def main(
    argv: list[str] | None = None,
    system=None,
    policy: Callable[[], DriverPolicy] = driver_policy,
) -> int:
    parser = argparse.ArgumentParser(prog="python -m dongleless.ports")
    parser.add_argument("command", choices=("install", "uninstall", "check"))
    command = parser.parse_args(argv).command
    try:
        if command == "check":
            if not check(system=system, policy=policy):
                print(POLICY_MESSAGE, file=sys.stderr)
                return BLOCKED_EXIT_CODE
        elif command == "install":
            install(system=system)
        else:
            uninstall(system=system)
    except DriverBlockedError as error:
        print(error, file=sys.stderr)
        return BLOCKED_EXIT_CODE
    except (SetupError, OSError, subprocess.TimeoutExpired) as error:
        print(f"Port {command} failed: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
