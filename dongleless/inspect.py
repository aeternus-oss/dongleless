"""Describe how Lovense Connect is built and where it reaches the dongle, without touching it."""

import json
import os
import struct
import sys
from collections.abc import Iterator
from pathlib import Path

from dongleless.connect import CONNECT_IMAGE_NAME, DebuggerError

REPORT_NAME = "connect-inspection.json"
FUSE_SENTINEL = b"dL7pKGdnNz796PbbjQWNKmHXBZaB9tsX"
# Electron's FuseV1Options, in wire order.
FUSE_NAMES = (
    "RunAsNode",
    "EnableCookieEncryption",
    "EnableNodeOptionsEnvironmentVariable",
    "EnableNodeCliInspectArguments",
    "EnableEmbeddedAsarIntegrityValidation",
    "OnlyLoadAppFromAsar",
    "LoadBrowserProcessSpecificV8Snapshot",
    "GrantFileProtocolExtraPrivileges",
)
FUSE_STATES = {"0": "disabled", "1": "enabled", "r": "removed"}
VERSION_SIGNATURE = struct.pack("<I", 0xFEEF04BD)
ASAR_HEADER_LIMIT = 64 * 1024 * 1024
SERIAL_HINT = "serial"
ELECTRON_LICENSE = "LICENSE.electron.txt"
NO_PORT_HINT = (
    "Connect has no debugging port. Start Dongleless, which restarts Connect once with one, "
    "then run inspect-connect again."
)
# Read-only: only typeof checks, property reads and key listings; getters are never invoked.
INSPECT_EXPRESSION = r"""(function(){
function attempt(read){try{return read()}catch(error){return "error: "+error}}
function functionNames(object){
var names=[];
for(var level=object;level&&level!==Object.prototype;level=Object.getPrototypeOf(level)){
Object.getOwnPropertyNames(level).forEach(function(name){
var descriptor=Object.getOwnPropertyDescriptor(level,name);
if(descriptor&&typeof descriptor.value==="function"&&/serial|dongle|port|usb/i.test(name)&&names.indexOf(name)<0)names.push(name);
});
}
return names;
}
return {
require:typeof require,
process:typeof process,
versions:attempt(function(){return typeof process==="object"&&process&&process.versions?JSON.parse(JSON.stringify(process.versions)):null}),
nw:typeof nw,
userAgent:attempt(function(){return typeof navigator==="object"?navigator.userAgent:null}),
serialModules:attempt(function(){return typeof require==="function"&&require.cache?Object.keys(require.cache).filter(function(key){return /serial/i.test(key)}):null}),
toyFunctions:attempt(function(){return typeof hy==="object"&&hy&&hy.toy?functionNames(hy.toy):null})
};
})()"""


def inspect_connect(processes, debugger, local_app_data: Path) -> dict:
    """Read Connect's files and, if it has a debugging port, its pages. Never closes or starts it."""
    folder = Path(local_app_data) / "Lovense" / "Connect"
    report: dict = {"install_path": str(folder), "installed": processes.is_installed()}
    if report["installed"]:
        report.update(_file_part(folder))
    report.update(_page_part(processes, debugger) if report["installed"] else _unavailable(None))
    return report


def main(*, processes=None, debugger=None, local_app_data: Path | str | None = None) -> int:
    local_app_data = local_app_data or os.environ.get("LOCALAPPDATA")
    if not local_app_data:
        print("LOCALAPPDATA is not set", file=sys.stderr)
        return 1
    if processes is None:
        from dongleless.connect import WindowsConnectProcesses

        processes = WindowsConnectProcesses(local_app_data)
    if debugger is None:
        from dongleless.connect import CdpDebugger

        debugger = CdpDebugger()
    report = inspect_connect(processes, debugger, Path(local_app_data))
    path = Path(local_app_data) / "Dongleless" / REPORT_NAME
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")
    except OSError as error:
        print(f"Cannot write {path}: {error}", file=sys.stderr)
        return 1
    print(path)
    return 0


def _file_part(folder: Path) -> dict:
    try:
        executable = (folder / CONNECT_IMAGE_NAME).read_bytes()
    except OSError as error:
        return {"version": None, "electron": f"unreadable: {error}", "serial_hints": _serial_hints(folder)}
    return {
        "version": _file_version(executable),
        "electron": _electron(executable, folder),
        "serial_hints": _serial_hints(folder),
    }


def _file_version(executable: bytes) -> str | None:
    """The file version from the executable's VS_FIXEDFILEINFO block."""
    start = executable.find(VERSION_SIGNATURE)
    if start < 0 or len(executable) < start + 16:
        return None
    most, least = struct.unpack_from("<II", executable, start + 8)
    return f"{most >> 16}.{most & 0xFFFF}.{least >> 16}.{least & 0xFFFF}"


def _electron(executable: bytes, folder: Path) -> dict | str:
    """The fuses, or what the folder says: Electron older than 12 carries none."""
    fuses = _fuses(executable)
    if fuses is not None:
        return fuses
    return "Electron without fuses" if (folder / ELECTRON_LICENSE).is_file() else "not Electron"


def _fuses(executable: bytes) -> dict | None:
    start = executable.find(FUSE_SENTINEL)
    if start < 0:
        return None
    header = start + len(FUSE_SENTINEL)
    if len(executable) < header + 2:
        return None
    version, length = executable[header], executable[header + 1]
    wire = executable[header + 2 : header + 2 + length].decode("ascii", errors="replace")
    fuses = {
        FUSE_NAMES[index] if index < len(FUSE_NAMES) else f"Fuse{index}": FUSE_STATES.get(value, value)
        for index, value in enumerate(wire)
    }
    return {"fuse_version": version, "fuse_wire": wire, "fuses": fuses}


def _serial_hints(folder: Path) -> list[str]:
    resources = folder / "resources"
    hints = set()
    for path in resources.rglob("*") if resources.is_dir() else ():
        if not path.is_file():
            continue
        relative = path.relative_to(resources).as_posix()
        if path.suffix.casefold() == ".node" or SERIAL_HINT in relative.casefold():
            hints.add(relative)
        if path.suffix.casefold() == ".asar":
            hints.update(
                f"{relative}/{entry}"
                for entry in _asar_entries(path)
                if entry.casefold().endswith(".node") or SERIAL_HINT in entry.casefold()
            )
    return sorted(hints)


def _asar_entries(path: Path) -> list[str]:
    """File paths listed in an asar archive's JSON header, or none if it cannot be read."""
    try:
        with path.open("rb") as archive:
            prefix = archive.read(16)
            if len(prefix) < 16:
                return []
            _, _, _, text_length = struct.unpack("<IIII", prefix)
            if text_length > ASAR_HEADER_LIMIT:
                return []
            header = json.loads(archive.read(text_length))
        return list(_walk_asar(header.get("files", {}), ""))
    except (OSError, ValueError, AttributeError):
        return []


def _walk_asar(files: dict, prefix: str) -> Iterator[str]:
    for name, entry in files.items():
        path = f"{prefix}{name}"
        if isinstance(entry, dict) and isinstance(entry.get("files"), dict):
            yield from _walk_asar(entry["files"], f"{path}/")
        else:
            yield path


def _page_part(processes, debugger) -> dict:
    try:
        running = processes.running()
    except OSError as error:
        return _unavailable(f"Cannot list Connect's processes: {error}")
    port = next((found.debugging_port for found in running if found.debugging_port), None)
    if port is None:
        return _unavailable(NO_PORT_HINT)
    try:
        pages = debugger.pages(port)
    except DebuggerError as error:
        return {"cdp": {"port": port, "error": str(error)}}
    return {"cdp": {"port": port, "pages": [_inspect_page(debugger, port, page) for page in pages]}}


def _inspect_page(debugger, port: int, page: str) -> dict:
    try:
        return {"page": page, "result": debugger.evaluate(port, page, INSPECT_EXPRESSION)}
    except DebuggerError as error:
        return {"page": page, "error": str(error)}


def _unavailable(hint: str | None) -> dict:
    return {"cdp": "unavailable", "cdp_hint": hint or "Connect is not installed for this user."}
