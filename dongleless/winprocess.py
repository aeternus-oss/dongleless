"""Find, inspect, kill and wait for Windows processes through kernel32, ntdll and shell32."""

import ctypes
import time
from collections.abc import Callable
from dataclasses import dataclass

DWORD = ctypes.c_uint32
BOOL = ctypes.c_int
HANDLE = ctypes.c_void_p
NTSTATUS = ctypes.c_int32

TH32CS_SNAPPROCESS = 0x00000002
INVALID_HANDLE_VALUE = ctypes.c_void_p(-1).value
PROCESS_TERMINATE = 0x0001
PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
SYNCHRONIZE = 0x00100000
WAIT_OBJECT_0 = 0x00000000
WAIT_TIMEOUT = 0x00000102
ERROR_ACCESS_DENIED = 5
ERROR_INVALID_PARAMETER = 87
ERROR_NO_MORE_FILES = 18
PROCESS_COMMAND_LINE_INFORMATION = 60
STATUS_INFO_LENGTH_MISMATCH = ctypes.c_int32(0xC0000004).value
STATUS_BUFFER_TOO_SMALL = ctypes.c_int32(0xC0000023).value
STATUS_BUFFER_OVERFLOW = ctypes.c_int32(0x80000005).value
MAX_PATH = 260
LONG_PATH = 32768


class PROCESSENTRY32W(ctypes.Structure):
    _fields_ = [
        ("dwSize", DWORD),
        ("cntUsage", DWORD),
        ("th32ProcessID", DWORD),
        ("th32DefaultHeapID", ctypes.c_size_t),
        ("th32ModuleID", DWORD),
        ("cntThreads", DWORD),
        ("th32ParentProcessID", DWORD),
        ("pcPriClassBase", ctypes.c_int32),
        ("dwFlags", DWORD),
        ("szExeFile", ctypes.c_wchar * MAX_PATH),
    ]


class UNICODE_STRING(ctypes.Structure):
    _fields_ = [
        ("Length", ctypes.c_uint16),
        ("MaximumLength", ctypes.c_uint16),
        ("Buffer", ctypes.c_void_p),
    ]


@dataclass(frozen=True)
class ProcessInfo:
    pid: int
    name: str


class WindowsProcessApi:
    """The few process calls Dongleless needs. Libraries are injectable so tests run on fakes."""

    def __init__(
        self,
        kernel32=None,
        ntdll=None,
        shell32=None,
        last_error: Callable[[], int] | None = None,
        clock: Callable[[], float] = time.monotonic,
    ):
        if kernel32 is None:
            kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
        if ntdll is None:
            ntdll = ctypes.WinDLL("ntdll")
        if shell32 is None:
            shell32 = ctypes.WinDLL("shell32", use_last_error=True)
        self._kernel32 = kernel32
        self._ntdll = ntdll
        self._shell32 = shell32
        self._last_error = last_error or ctypes.get_last_error
        self._clock = clock
        _declare(kernel32, ntdll, shell32)

    def list_processes(self) -> list[ProcessInfo]:
        snapshot = self._kernel32.CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
        if snapshot is None or snapshot == INVALID_HANDLE_VALUE:
            raise OSError(f"Cannot list processes: error {self._last_error()}")
        try:
            entry = PROCESSENTRY32W()
            entry.dwSize = ctypes.sizeof(PROCESSENTRY32W)
            found = []
            more = self._kernel32.Process32FirstW(snapshot, ctypes.byref(entry))
            while more:
                found.append(ProcessInfo(entry.th32ProcessID, entry.szExeFile))
                more = self._kernel32.Process32NextW(snapshot, ctypes.byref(entry))
            error = self._last_error()
            if error != ERROR_NO_MORE_FILES:
                raise OSError(f"Cannot list processes: error {error}")
            return found
        finally:
            self._kernel32.CloseHandle(snapshot)

    def image_path(self, pid: int) -> str | None:
        """The full path of the process's executable, or None when access is denied or it is gone."""
        handle = self._kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
        if not handle:
            return None
        try:
            buffer = ctypes.create_unicode_buffer(LONG_PATH)
            size = DWORD(LONG_PATH)
            if not self._kernel32.QueryFullProcessImageNameW(handle, 0, buffer, ctypes.byref(size)):
                return None
            return buffer.value[: size.value]
        finally:
            self._kernel32.CloseHandle(handle)

    def command_line(self, pid: int) -> list[str] | None:
        """The process's arguments, or None when access is denied or it is gone."""
        handle = self._kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
        if not handle:
            return None
        try:
            text = self._read_command_line(handle)
        finally:
            self._kernel32.CloseHandle(handle)
        if text is None:
            return None
        return self._split(text)

    def kill(self, pid: int) -> bool:
        """True when the process was terminated, False when it was already gone. Raises OSError otherwise."""
        handle = self._kernel32.OpenProcess(PROCESS_TERMINATE | SYNCHRONIZE, False, pid)
        if not handle:
            error = self._last_error()
            if error == ERROR_INVALID_PARAMETER:
                return False
            raise OSError(f"Cannot open process {pid}: error {error}")
        try:
            if self._kernel32.TerminateProcess(handle, 1):
                return True
            error = self._last_error()
            # Terminating a process that is already exiting fails with access denied.
            if self._kernel32.WaitForSingleObject(handle, 0) == WAIT_OBJECT_0:
                return False
            raise OSError(f"Cannot terminate process {pid}: error {error}")
        finally:
            self._kernel32.CloseHandle(handle)

    def wait_gone(self, pids: list[int], timeout: float) -> list[int]:
        """Waits up to `timeout` seconds in total and returns the pids still alive."""
        deadline = self._clock() + timeout
        alive = []
        for pid in pids:
            handle = self._kernel32.OpenProcess(SYNCHRONIZE, False, pid)
            if not handle:
                if self._last_error() != ERROR_INVALID_PARAMETER:
                    alive.append(pid)
                continue
            try:
                remaining = max(0, int((deadline - self._clock()) * 1000))
                if self._kernel32.WaitForSingleObject(handle, remaining) != WAIT_OBJECT_0:
                    alive.append(pid)
            finally:
                self._kernel32.CloseHandle(handle)
        return alive

    def _read_command_line(self, handle) -> str | None:
        size = 1024
        while size <= 1 << 20:
            buffer = ctypes.create_string_buffer(size)
            needed = ctypes.c_ulong(0)
            status = self._ntdll.NtQueryInformationProcess(
                handle, PROCESS_COMMAND_LINE_INFORMATION, buffer, size, ctypes.byref(needed)
            )
            if status in (STATUS_INFO_LENGTH_MISMATCH, STATUS_BUFFER_TOO_SMALL, STATUS_BUFFER_OVERFLOW):
                size = max(needed.value, size * 2)
                continue
            if status < 0:
                return None
            text = UNICODE_STRING.from_buffer(buffer)
            if not text.Buffer or not text.Length:
                return ""
            return ctypes.wstring_at(text.Buffer, text.Length // 2)
        return None

    def _split(self, text: str) -> list[str]:
        # An empty string would make CommandLineToArgvW return the caller's own path.
        if not text.strip():
            return []
        count = ctypes.c_int(0)
        argv = self._shell32.CommandLineToArgvW(text, ctypes.byref(count))
        if not argv:
            raise OSError(f"Cannot split a command line: error {self._last_error()}")
        try:
            return [argv[index] for index in range(count.value)]
        finally:
            self._kernel32.LocalFree(argv)


def _declare(kernel32, ntdll, shell32) -> None:
    """Sets argtypes and restype so handles and pointers keep their full width on 64-bit Windows."""
    _signature(kernel32.CreateToolhelp32Snapshot, HANDLE, DWORD, DWORD)
    _signature(kernel32.Process32FirstW, BOOL, HANDLE, ctypes.POINTER(PROCESSENTRY32W))
    _signature(kernel32.Process32NextW, BOOL, HANDLE, ctypes.POINTER(PROCESSENTRY32W))
    _signature(kernel32.OpenProcess, HANDLE, DWORD, BOOL, DWORD)
    _signature(kernel32.CloseHandle, BOOL, HANDLE)
    _signature(
        kernel32.QueryFullProcessImageNameW, BOOL, HANDLE, DWORD, ctypes.c_wchar_p, ctypes.POINTER(DWORD)
    )
    _signature(kernel32.TerminateProcess, BOOL, HANDLE, ctypes.c_uint)
    _signature(kernel32.WaitForSingleObject, DWORD, HANDLE, DWORD)
    _signature(kernel32.LocalFree, HANDLE, ctypes.c_void_p)
    _signature(
        ntdll.NtQueryInformationProcess,
        NTSTATUS,
        HANDLE,
        ctypes.c_int,
        ctypes.c_void_p,
        ctypes.c_ulong,
        ctypes.POINTER(ctypes.c_ulong),
    )
    _signature(shell32.CommandLineToArgvW, ctypes.POINTER(ctypes.c_wchar_p), ctypes.c_wchar_p, ctypes.POINTER(ctypes.c_int))


def _signature(function, restype, *argtypes) -> None:
    function.restype = restype
    function.argtypes = list(argtypes)
