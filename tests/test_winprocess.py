import ctypes

import pytest

from dongleless.winprocess import (
    ERROR_ACCESS_DENIED,
    ERROR_INVALID_PARAMETER,
    ERROR_NO_MORE_FILES,
    STATUS_INFO_LENGTH_MISMATCH,
    UNICODE_STRING,
    WAIT_OBJECT_0,
    WAIT_TIMEOUT,
    ProcessInfo,
    WindowsProcessApi,
)


class FakeFunction:
    def __init__(self, implementation):
        self.implementation = implementation
        self.restype = None
        self.argtypes = None

    def __call__(self, *arguments):
        return self.implementation(*arguments)


class FakeKernel32:
    """A process table: pid -> name, plus per-pid failures, with handle bookkeeping."""

    def __init__(self, processes=(), denied=(), stubborn=(), exiting=()):
        self.processes = dict(processes)
        self.denied = set(denied)
        self.stubborn = set(stubborn)
        self.exiting = set(exiting)
        self.error = 0
        self.open_handles = {}
        self.next_handle = 100
        self.terminated = []
        for name in (
            "CreateToolhelp32Snapshot",
            "Process32FirstW",
            "Process32NextW",
            "OpenProcess",
            "CloseHandle",
            "QueryFullProcessImageNameW",
            "TerminateProcess",
            "WaitForSingleObject",
            "LocalFree",
        ):
            setattr(self, name, FakeFunction(getattr(self, "_" + name)))

    def _handle(self, value):
        self.next_handle += 1
        self.open_handles[self.next_handle] = value
        return self.next_handle

    def _CreateToolhelp32Snapshot(self, flags, pid):
        return self._handle(list(self.processes.items()))

    def _Process32FirstW(self, snapshot, entry):
        self.cursor = 0
        return self._fill(snapshot, entry)

    def _Process32NextW(self, snapshot, entry):
        self.cursor += 1
        return self._fill(snapshot, entry)

    def _fill(self, snapshot, entry):
        table = self.open_handles[snapshot]
        if self.cursor >= len(table):
            self.error = ERROR_NO_MORE_FILES
            return 0
        pid, name = table[self.cursor]
        entry._obj.th32ProcessID = pid
        entry._obj.szExeFile = name
        return 1

    def _OpenProcess(self, access, inherit, pid):
        if pid not in self.processes:
            self.error = ERROR_INVALID_PARAMETER
            return None
        if pid in self.denied:
            self.error = ERROR_ACCESS_DENIED
            return None
        return self._handle(pid)

    def _CloseHandle(self, handle):
        del self.open_handles[handle]
        return 1

    def _QueryFullProcessImageNameW(self, handle, flags, buffer, size):
        path = "C:\\Apps\\" + self.processes[self.open_handles[handle]]
        buffer.value = path
        size._obj.value = len(path)
        return 1

    def _TerminateProcess(self, handle, code):
        pid = self.open_handles[handle]
        if pid in self.stubborn or pid in self.exiting:
            self.error = ERROR_ACCESS_DENIED
            return 0
        self.terminated.append(pid)
        return 1

    def _WaitForSingleObject(self, handle, milliseconds):
        pid = self.open_handles[handle]
        return WAIT_TIMEOUT if pid in self.stubborn else WAIT_OBJECT_0

    def _LocalFree(self, memory):
        return None


class FakeLibrary:
    def __init__(self, **functions):
        for name, implementation in functions.items():
            setattr(self, name, FakeFunction(implementation))


def api(kernel32):
    return WindowsProcessApi(
        kernel32=kernel32,
        ntdll=FakeLibrary(NtQueryInformationProcess=lambda *arguments: -1),
        shell32=FakeLibrary(CommandLineToArgvW=lambda *arguments: None),
        last_error=lambda: kernel32.error,
    )


def test_every_handle_returning_call_is_declared_pointer_wide():
    kernel32 = FakeKernel32()
    api(kernel32)

    for name in ("CreateToolhelp32Snapshot", "OpenProcess", "LocalFree"):
        assert getattr(kernel32, name).restype is ctypes.c_void_p, name
    assert kernel32.CloseHandle.argtypes == [ctypes.c_void_p]


def test_processes_are_listed_with_their_image_names_and_the_snapshot_is_closed():
    kernel32 = FakeKernel32({4: "System", 1200: "Lovense_Connect.exe"})

    assert api(kernel32).list_processes() == [ProcessInfo(4, "System"), ProcessInfo(1200, "Lovense_Connect.exe")]
    assert kernel32.open_handles == {}


def test_image_path_is_none_when_access_is_denied_or_the_process_is_gone():
    kernel32 = FakeKernel32({1: "a.exe", 2: "b.exe"}, denied={2})
    system = api(kernel32)

    assert system.image_path(1) == "C:\\Apps\\a.exe"
    assert system.image_path(2) is None
    assert system.image_path(3) is None
    assert kernel32.open_handles == {}


def test_command_line_is_none_when_access_is_denied_or_the_query_fails():
    kernel32 = FakeKernel32({1: "a.exe", 2: "b.exe"}, denied={2})
    system = api(kernel32)

    assert system.command_line(2) is None
    assert system.command_line(1) is None
    assert kernel32.open_handles == {}


def test_kill_reports_whether_it_terminated_a_live_process():
    kernel32 = FakeKernel32({1: "a.exe", 2: "b.exe"}, exiting={2})
    system = api(kernel32)

    assert system.kill(1) is True
    assert system.kill(2) is False
    assert system.kill(3) is False
    assert kernel32.terminated == [1]
    assert kernel32.open_handles == {}


@pytest.mark.parametrize("failure", ["denied", "stubborn"])
def test_kill_raises_when_the_process_cannot_be_terminated(failure):
    kernel32 = FakeKernel32({1: "a.exe"}, **{failure: {1}})

    with pytest.raises(OSError):
        api(kernel32).kill(1)
    assert kernel32.open_handles == {}


def test_wait_gone_returns_only_the_processes_still_alive():
    kernel32 = FakeKernel32({1: "a.exe", 2: "b.exe", 3: "c.exe"}, stubborn={2}, denied={3})

    assert api(kernel32).wait_gone([1, 2, 3, 4], timeout=0.1) == [2, 3]
    assert kernel32.open_handles == {}


def test_command_line_is_read_after_growing_the_buffer_and_split_into_arguments():
    kernel32 = FakeKernel32({1: "Lovense_Connect.exe"})
    text = '"C:\\Apps\\Lovense_Connect.exe" --remote-debugging-port=9333'
    stored = ctypes.create_unicode_buffer(text)
    sizes = []

    def query(handle, information_class, buffer, size, needed):
        sizes.append(size)
        if size < 4096:
            needed._obj.value = 4096
            return STATUS_INFO_LENGTH_MISMATCH
        header = UNICODE_STRING.from_buffer(buffer)
        header.Length = len(text) * 2
        header.Buffer = ctypes.addressof(stored)
        return 0

    split = []

    def command_line_to_argv(line, count):
        split.append(line)
        count._obj.value = 2
        return (ctypes.c_wchar_p * 2)("C:\\Apps\\Lovense_Connect.exe", "--remote-debugging-port=9333")

    system = WindowsProcessApi(
        kernel32=kernel32,
        ntdll=FakeLibrary(NtQueryInformationProcess=query),
        shell32=FakeLibrary(CommandLineToArgvW=command_line_to_argv),
        last_error=lambda: kernel32.error,
    )

    assert system.command_line(1) == ["C:\\Apps\\Lovense_Connect.exe", "--remote-debugging-port=9333"]
    assert sizes == [1024, 4096]
    assert split == [text]
    assert kernel32.open_handles == {}
