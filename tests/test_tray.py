import ctypes
import queue
import struct
import sys
import threading

import pytest

from dongleless import tray

HEADER_BYTES = 6 + 16


def pixel(icon: bytes, x: int, y: int, size: int) -> tuple[int, int, int, int]:
    """The BGRA pixel at (x, y) counted from the top left; the bitmap is stored bottom up."""
    offset = HEADER_BYTES + 40 + ((size - 1 - y) * size + x) * 4
    return tuple(icon[offset : offset + 4])


def test_a_circle_icon_is_a_32_bit_ico_with_a_transparent_corner():
    icon = tray.circle_icon("#2e9e44")

    assert struct.unpack_from("<HHH", icon) == (0, 1, 1)
    width, height, _, _, planes, bits, length, offset = struct.unpack_from("<BBBBHHII", icon, 6)
    assert (width, height, planes, bits, offset) == (32, 32, 1, 32, HEADER_BYTES)
    assert len(icon) == offset + length
    # Header, BGRA pixels and the 1-bit mask; the header declares both heights.
    assert length == 40 + 32 * 32 * 4 + 32 * 4
    assert struct.unpack_from("<Iii", icon, offset) == (40, 32, 64)
    assert pixel(icon, 16, 16, 32) == (0x44, 0x9E, 0x2E, 0xFF)
    assert pixel(icon, 0, 0, 32) == (0, 0, 0, 0)


def test_a_circle_icon_takes_another_size():
    icon = tray.circle_icon("#c62828", size=16)

    assert struct.unpack_from("<BB", icon, 6) == (16, 16)
    assert pixel(icon, 8, 8, 16) == (0x28, 0x28, 0xC6, 0xFF)


WM_DESTROY = 0x0002
WM_CLOSE = 0x0010
WM_RBUTTONUP = 0x0205
NIM_ADD, NIM_MODIFY, NIM_DELETE = 0, 1, 2
MF_GRAYED = 0x1
TASKBAR_CREATED = 0xC123
WINDOW = 0x7_0000_0001
GREEN, AMBER = "#2e9e44", "#e0a100"


class Function:
    """Stands in for a DLL function, which, unlike a method, accepts restype and argtypes."""

    def __init__(self, implementation):
        self.implementation = implementation

    def __call__(self, *args):
        return self.implementation(*args)


class Library:
    def __init__(self, **functions):
        for name, implementation in functions.items():
            setattr(self, name, Function(implementation))


class FakeWindows:
    """The window, message queue, menu, icons and notification area of a fake Windows."""

    def __init__(self, pick_quit=True, window=WINDOW):
        self.pick_quit = pick_quit
        self.messages = queue.Queue()
        self.notifications = []
        self.menus = []
        self.live_menus = set()
        self.live_icons = {}
        self.icon_handles = 0
        self.window_alive = False
        self.class_registered = False
        self.procedure = None
        self.user32 = Library(
            RegisterWindowMessageW=lambda name: TASKBAR_CREATED,
            RegisterClassExW=self.register_class,
            UnregisterClassW=self.unregister_class,
            CreateWindowExW=lambda *args: self.create_window(window),
            DestroyWindow=self.destroy_window,
            DefWindowProcW=lambda *args: 0,
            GetMessageW=self.get_message,
            TranslateMessage=lambda message: 0,
            DispatchMessageW=self.dispatch,
            PostMessageW=self.post,
            PostQuitMessage=lambda code: self.messages.put(None),
            CreatePopupMenu=self.create_menu,
            AppendMenuW=lambda menu, flags, item, text: self.menus[-1].append((flags, item, text)) or 1,
            TrackPopupMenu=self.track_menu,
            DestroyMenu=lambda menu: self.live_menus.remove(menu) or 1,
            GetCursorPos=lambda point: 1,
            SetForegroundWindow=lambda window: 1,
            CreateIconFromResourceEx=self.create_icon,
            DestroyIcon=lambda icon: self.live_icons.pop(icon) and 1,
        )
        self.shell32 = Library(Shell_NotifyIconW=self.notify)
        self.kernel32 = Library(GetModuleHandleW=lambda name: 0x1_4000_0000)

    def register_class(self, reference):
        self.class_registered = True
        self.procedure = reference._obj.lpfnWndProc
        return 1

    def unregister_class(self, name, instance):
        self.class_registered = False
        return 1

    def create_window(self, window):
        self.window_alive = bool(window)
        return window

    def destroy_window(self, window):
        self.procedure(window, WM_DESTROY, 0, 0)
        self.window_alive = False
        return 1

    def post(self, window, message, wparam, lparam):
        self.messages.put((window, message, wparam, lparam))
        return 1

    def get_message(self, reference, window, first, last):
        queued = self.messages.get(timeout=5)
        if queued is None:
            return 0
        message = reference._obj
        message.hwnd, message.message, message.wParam, message.lParam = queued
        return 1

    def dispatch(self, reference):
        message = reference._obj
        return self.procedure(message.hwnd, message.message, message.wParam, message.lParam)

    def create_menu(self):
        self.menus.append([])
        self.live_menus.add(len(self.menus))
        return len(self.menus)

    def track_menu(self, menu, flags, x, y, reserved, window, rectangle):
        return self.menus[-1][-1][1] if self.pick_quit else 0

    def create_icon(self, bits, size, is_icon, version, width, height, flags):
        self.icon_handles += 1
        self.live_icons[self.icon_handles] = ctypes.string_at(bits, size)
        return self.icon_handles

    def notify(self, message, reference):
        data = reference._obj
        image = self.live_icons.get(data.hIcon)
        # The colour of the middle pixel tells which circle is shown.
        colour = None
        if image is not None:
            middle = 40 + (16 * 32 + 16) * 4
            colour = "#" + bytes(reversed(image[middle : middle + 3])).hex()
        self.notifications.append((message, data.szTip, colour))
        return 1

    def tray(self, on_quit=lambda: None):
        return tray.NativeTray(
            "Waiting",
            "Waiting status",
            "Quit",
            on_quit,
            user32=self.user32,
            shell32=self.shell32,
            kernel32=self.kernel32,
        )

    def right_click(self, icon_message):
        self.post(WINDOW, icon_message, 1, WM_RBUTTONUP)


def run_while(windows, subject, setup):
    """Run the tray with a watcher that calls `setup` and then removes the icon."""

    def watch(shown):
        try:
            setup(shown)
        finally:
            shown.stop()

    subject.run(watch)


def test_the_icon_shows_each_state_and_is_removed_on_stop():
    windows = FakeWindows()
    subject = windows.tray()
    subject.set_state(AMBER, "Waiting", "Waiting status")

    run_while(windows, subject, lambda shown: shown.set_state(GREEN, "Ready", "Ready status"))

    assert windows.notifications == [
        (NIM_ADD, "Waiting", AMBER),
        (NIM_MODIFY, "Ready", GREEN),
        (NIM_DELETE, "", None),
    ]
    assert windows.live_icons == {}
    assert not windows.window_alive
    assert not windows.class_registered


def test_the_menu_has_a_greyed_status_line_and_quit():
    windows = FakeWindows()
    quitting = threading.Event()
    subject = windows.tray(on_quit=quitting.set)

    def setup(shown):
        shown.set_state(GREEN, "Ready", "Ready status")
        windows.right_click(tray.TRAY_MESSAGE)
        assert quitting.wait(5)

    run_while(windows, subject, setup)

    [(status_flags, _, status), (quit_flags, _, quit_label)] = windows.menus[0]
    assert (status, quit_label) == ("Ready status", "Quit")
    assert status_flags & MF_GRAYED and not quit_flags & MF_GRAYED
    assert windows.live_menus == set()


def test_closing_the_menu_without_a_choice_keeps_running():
    windows = FakeWindows(pick_quit=False)
    quits = []
    subject = windows.tray(on_quit=lambda: quits.append(True))

    def setup(shown):
        windows.right_click(tray.TRAY_MESSAGE)
        shown.set_state(GREEN, "Ready", "Ready status")

    run_while(windows, subject, setup)

    assert quits == []
    assert len(windows.menus) == 1


def test_a_request_to_close_the_window_quits_like_the_menu():
    windows = FakeWindows()
    quitting = threading.Event()
    subject = windows.tray(on_quit=quitting.set)
    alive = []

    def setup(shown):
        windows.post(WINDOW, WM_CLOSE, 0, 0)
        assert quitting.wait(5)
        alive.append(windows.window_alive)

    run_while(windows, subject, setup)

    assert alive == [True]


def test_the_icon_returns_with_the_current_state_when_explorer_restarts():
    windows = FakeWindows()
    subject = windows.tray()

    def setup(shown):
        shown.set_state(GREEN, "Ready", "Ready status")
        windows.post(WINDOW, TASKBAR_CREATED, 0, 0)

    run_while(windows, subject, setup)

    assert [entry for entry in windows.notifications if entry[0] == NIM_ADD][-1] == (NIM_ADD, "Ready", GREEN)


def test_a_setup_that_fails_is_logged_and_ends_the_tray(caplog):
    windows = FakeWindows()

    def fail(shown):
        raise OSError("watcher broke")

    windows.tray().run(fail)

    assert "watcher broke" in caplog.text
    assert windows.notifications[-1][0] == NIM_DELETE


def test_a_window_that_cannot_be_created_is_reported():
    windows = FakeWindows(window=None)

    with pytest.raises(OSError):
        windows.tray().run(lambda shown: None)

    assert not windows.class_registered
    assert windows.live_icons == {}


def test_every_function_that_is_called_declares_its_signature():
    windows = FakeWindows()

    windows.tray()

    for library in (windows.user32, windows.shell32, windows.kernel32):
        for name, function in vars(library).items():
            assert hasattr(function, "restype") and hasattr(function, "argtypes"), name


@pytest.mark.skipif(sys.platform != "win32", reason="calls the real Win32 API")
def test_the_real_windows_api_runs_the_tray_to_the_end():
    assert ctypes.sizeof(tray.NOTIFYICONDATAW) == (976 if sys.maxsize > 2**32 else 956)
    subject = tray.NativeTray("Test", "Test status", "Quit", lambda: None)
    reached = []

    def setup(shown):
        shown.set_state(GREEN, "Ready", "Ready status")
        reached.append(True)
        shown.stop()

    subject.run(setup)

    assert reached == [True]
