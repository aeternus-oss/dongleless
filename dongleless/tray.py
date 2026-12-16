"""The icon next to the clock, drawn with the Windows API through ctypes."""

import ctypes
import logging
import struct
import threading
from collections.abc import Callable

from dongleless.winprocess import BOOL, DWORD, HANDLE

UINT = ctypes.c_uint32
WPARAM = ctypes.c_size_t
LPARAM = ctypes.c_ssize_t
LRESULT = ctypes.c_ssize_t
# Only Windows has stdcall; the fallback lets the tests run elsewhere, and x64 Windows has one convention.
WNDPROC = getattr(ctypes, "WINFUNCTYPE", ctypes.CFUNCTYPE)(LRESULT, HANDLE, UINT, WPARAM, LPARAM)

WM_NULL = 0x0000
WM_DESTROY = 0x0002
WM_CLOSE = 0x0010
WM_RBUTTONUP = 0x0205
WM_APP = 0x8000
# What the notification area sends for mouse events over the icon.
TRAY_MESSAGE = WM_APP
REFRESH_MESSAGE = WM_APP + 1
STOP_MESSAGE = WM_APP + 2
NIM_ADD, NIM_MODIFY, NIM_DELETE = 0, 1, 2
NIF_MESSAGE, NIF_ICON, NIF_TIP = 0x1, 0x2, 0x4
MF_STRING, MF_GRAYED = 0x0, 0x1
TPM_RIGHTBUTTON, TPM_NONOTIFY, TPM_RETURNCMD = 0x0002, 0x0080, 0x0100
ICON_ID = 1
QUIT_ITEM = 1
CLASS_NAME = "Dongleless.Tray"
ICON_RESOURCE_VERSION = 0x00030000
NEUTRAL_COLOR = "#8a8a8a"

logger = logging.getLogger(__name__)

ICON_HEADER = struct.Struct("<HHH")
ICON_ENTRY = struct.Struct("<BBBBHHII")
BITMAP_HEADER = struct.Struct("<IiiHHIIiiII")


def circle_icon(rgb: str, size: int = 32) -> bytes:
    """An ICO file holding a filled circle of the `#rrggbb` colour on a transparent square."""
    red, green, blue = bytes.fromhex(rgb.removeprefix("#"))
    inside, outside = bytes((blue, green, red, 255)), bytes(4)
    radius = size / 2 - size / 16
    center = size / 2
    pixels = b"".join(
        inside if (x + 0.5 - center) ** 2 + (y + 0.5 - center) ** 2 <= radius**2 else outside
        for y in range(size)
        for x in range(size)
    )
    # The alpha channel decides transparency, so the 1-bit mask stays empty; its rows pad to 4 bytes.
    mask = bytes((size + 31) // 32 * 4 * size)
    # The height covers the colour bitmap and the mask.
    header = BITMAP_HEADER.pack(BITMAP_HEADER.size, size, size * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    image = header + pixels + mask
    offset = ICON_HEADER.size + ICON_ENTRY.size
    entry = ICON_ENTRY.pack(size, size, 0, 0, 1, 32, len(image), offset)
    return ICON_HEADER.pack(0, 1, 1) + entry + image


class POINT(ctypes.Structure):
    _fields_ = [("x", ctypes.c_int32), ("y", ctypes.c_int32)]


class MSG(ctypes.Structure):
    _fields_ = [
        ("hwnd", HANDLE),
        ("message", UINT),
        ("wParam", WPARAM),
        ("lParam", LPARAM),
        ("time", DWORD),
        ("pt", POINT),
    ]


class WNDCLASSEXW(ctypes.Structure):
    _fields_ = [
        ("cbSize", UINT),
        ("style", UINT),
        ("lpfnWndProc", WNDPROC),
        ("cbClsExtra", ctypes.c_int),
        ("cbWndExtra", ctypes.c_int),
        ("hInstance", HANDLE),
        ("hIcon", HANDLE),
        ("hCursor", HANDLE),
        ("hbrBackground", HANDLE),
        ("lpszMenuName", ctypes.c_wchar_p),
        ("lpszClassName", ctypes.c_wchar_p),
        ("hIconSm", HANDLE),
    ]


class NOTIFYICONDATAW(ctypes.Structure):
    _fields_ = [
        ("cbSize", DWORD),
        ("hWnd", HANDLE),
        ("uID", UINT),
        ("uFlags", UINT),
        ("uCallbackMessage", UINT),
        ("hIcon", HANDLE),
        ("szTip", ctypes.c_wchar * 128),
        ("dwState", DWORD),
        ("dwStateMask", DWORD),
        ("szInfo", ctypes.c_wchar * 256),
        ("uVersion", UINT),
        ("szInfoTitle", ctypes.c_wchar * 64),
        ("dwInfoFlags", DWORD),
        ("guidItem", DWORD * 4),
        ("hBalloonIcon", HANDLE),
    ]


class NativeTray:
    """A notification area icon with a menu holding a status line and Quit.

    `run` owns the window and every Windows handle on the calling thread; `set_state` and
    `stop` may be called from any thread. Libraries are injectable so tests run on fakes.
    """

    def __init__(
        self,
        tooltip: str,
        status: str,
        quit_label: str,
        on_quit: Callable[[], None],
        *,
        user32=None,
        shell32=None,
        kernel32=None,
    ):
        if user32 is None:
            user32 = ctypes.WinDLL("user32", use_last_error=True)
        if shell32 is None:
            shell32 = ctypes.WinDLL("shell32", use_last_error=True)
        if kernel32 is None:
            kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
        self._user32 = user32
        self._shell32 = shell32
        self._kernel32 = kernel32
        _declare(user32, shell32, kernel32)
        self._quit_label = quit_label
        self._on_quit = on_quit
        # Replaced as a whole, so the window thread never sees half of a new state.
        self._state = (NEUTRAL_COLOR, tooltip, status)
        self._window = None
        self._icon = None
        self._taskbar_created = None

    def set_state(self, color: str, tooltip: str, status: str) -> None:
        self._state = (color, tooltip, status)
        self._post(REFRESH_MESSAGE)

    def stop(self) -> None:
        self._post(STOP_MESSAGE)

    def run(self, setup: Callable[["NativeTray"], None]) -> None:
        """Show the icon, call `setup` on another thread and handle messages until `stop`."""
        self._taskbar_created = self._user32.RegisterWindowMessageW("TaskbarCreated")
        procedure = WNDPROC(self._handle_message)
        instance = self._kernel32.GetModuleHandleW(None)
        window_class = WNDCLASSEXW(
            cbSize=ctypes.sizeof(WNDCLASSEXW),
            lpfnWndProc=procedure,
            hInstance=instance,
            lpszClassName=CLASS_NAME,
        )
        if not self._user32.RegisterClassExW(ctypes.byref(window_class)):
            raise OSError(f"Cannot register the tray window class: error {_last_error()}")
        try:
            # A hidden top-level window: a message-only one would not hear that Explorer restarted.
            self._window = self._user32.CreateWindowExW(
                0, CLASS_NAME, CLASS_NAME, 0, 0, 0, 0, 0, None, None, instance, None
            )
            if not self._window:
                raise OSError(f"Cannot create the tray window: error {_last_error()}")
            self._show(NIM_ADD)
            self._pump_while(threading.Thread(target=self._run_setup, args=(setup,)))
        finally:
            if self._window:
                self._user32.DestroyWindow(self._window)
            self._user32.UnregisterClassW(CLASS_NAME, instance)

    def _pump_while(self, watcher: threading.Thread) -> None:
        watcher.start()
        stopped = False
        try:
            message = MSG()
            while result := self._user32.GetMessageW(ctypes.byref(message), None, 0, 0):
                if result == -1:
                    raise OSError(f"Cannot read window messages: error {_last_error()}")
                self._user32.TranslateMessage(ctypes.byref(message))
                self._user32.DispatchMessageW(ctypes.byref(message))
            stopped = True
        finally:
            # Without its window the tray cannot be quit, so the watcher is told to finish.
            if not stopped:
                self._on_quit()
            watcher.join()

    def _run_setup(self, setup: Callable[["NativeTray"], None]) -> None:
        try:
            setup(self)
        # The program has no terminal, so the log is the only place a failure can be seen.
        except Exception:
            logger.exception("The tray stopped working")
            self.stop()

    def _post(self, message: int) -> None:
        window = self._window
        if window:
            self._user32.PostMessageW(window, message, 0, 0)

    def _handle_message(self, window, message, wparam, lparam) -> int:
        try:
            if message == TRAY_MESSAGE:
                if lparam == WM_RBUTTONUP:
                    self._show_menu(window)
            elif message == REFRESH_MESSAGE:
                self._show(NIM_MODIFY)
            elif message == self._taskbar_created:
                self._show(NIM_ADD)
            elif message == STOP_MESSAGE:
                self._user32.DestroyWindow(window)
            elif message == WM_CLOSE:
                self._on_quit()
            elif message == WM_DESTROY:
                self._remove()
                self._user32.PostQuitMessage(0)
            else:
                return self._user32.DefWindowProcW(window, message, wparam, lparam)
        # ctypes would only print an exception that escapes into Windows.
        except Exception:
            logger.exception("Cannot handle window message %s", message)
        return 0

    def _show(self, action: int) -> None:
        color, tooltip, _status = self._state
        previous, self._icon = self._icon, self._create_icon(color)
        data = self._icon_data()
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP
        data.uCallbackMessage = TRAY_MESSAGE
        data.hIcon = self._icon
        data.szTip = tooltip
        if not self._shell32.Shell_NotifyIconW(action, ctypes.byref(data)):
            # Explorer may not be running yet; its TaskbarCreated message adds the icon later.
            logger.warning("Cannot show the tray icon")
        if previous:
            self._user32.DestroyIcon(previous)

    def _remove(self) -> None:
        self._shell32.Shell_NotifyIconW(NIM_DELETE, ctypes.byref(self._icon_data()))
        if self._icon:
            self._user32.DestroyIcon(self._icon)
        self._icon = None
        self._window = None

    def _icon_data(self) -> NOTIFYICONDATAW:
        return NOTIFYICONDATAW(cbSize=ctypes.sizeof(NOTIFYICONDATAW), hWnd=self._window, uID=ICON_ID)

    def _create_icon(self, color: str):
        image = circle_icon(color)[ICON_HEADER.size + ICON_ENTRY.size :]
        bits = (ctypes.c_ubyte * len(image)).from_buffer_copy(image)
        icon = self._user32.CreateIconFromResourceEx(
            bits, len(image), True, ICON_RESOURCE_VERSION, 0, 0, 0
        )
        if not icon:
            raise OSError(f"Cannot create the tray icon: error {_last_error()}")
        return icon

    def _show_menu(self, window) -> None:
        menu = self._user32.CreatePopupMenu()
        if not menu:
            raise OSError(f"Cannot create the tray menu: error {_last_error()}")
        try:
            self._user32.AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, self._state[2])
            self._user32.AppendMenuW(menu, MF_STRING, QUIT_ITEM, self._quit_label)
            cursor = POINT()
            self._user32.GetCursorPos(ctypes.byref(cursor))
            # Without the foreground and the empty message the menu does not close when clicking away.
            self._user32.SetForegroundWindow(window)
            flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON
            chosen = self._user32.TrackPopupMenu(menu, flags, cursor.x, cursor.y, 0, window, None)
            self._user32.PostMessageW(window, WM_NULL, 0, 0)
        finally:
            self._user32.DestroyMenu(menu)
        if chosen == QUIT_ITEM:
            self._on_quit()


def _last_error() -> int:
    # ctypes keeps the Windows error only on Windows; fakes elsewhere have none.
    return getattr(ctypes, "get_last_error", lambda: 0)()


def _declare(user32, shell32, kernel32) -> None:
    """Sets argtypes and restype so handles and pointers keep their full width on 64-bit Windows."""
    integer = ctypes.c_int
    text = ctypes.c_wchar_p
    message = ctypes.POINTER(MSG)
    _signature(user32.RegisterWindowMessageW, UINT, text)
    _signature(user32.RegisterClassExW, ctypes.c_uint16, ctypes.POINTER(WNDCLASSEXW))
    _signature(user32.UnregisterClassW, BOOL, text, HANDLE)
    _signature(
        user32.CreateWindowExW,
        HANDLE,
        DWORD,
        text,
        text,
        DWORD,
        integer,
        integer,
        integer,
        integer,
        HANDLE,
        HANDLE,
        HANDLE,
        ctypes.c_void_p,
    )
    _signature(user32.DestroyWindow, BOOL, HANDLE)
    _signature(user32.DefWindowProcW, LRESULT, HANDLE, UINT, WPARAM, LPARAM)
    _signature(user32.GetMessageW, BOOL, message, HANDLE, UINT, UINT)
    _signature(user32.TranslateMessage, BOOL, message)
    _signature(user32.DispatchMessageW, LRESULT, message)
    _signature(user32.PostMessageW, BOOL, HANDLE, UINT, WPARAM, LPARAM)
    _signature(user32.PostQuitMessage, None, integer)
    _signature(user32.CreatePopupMenu, HANDLE)
    _signature(user32.AppendMenuW, BOOL, HANDLE, UINT, ctypes.c_size_t, text)
    _signature(user32.TrackPopupMenu, BOOL, HANDLE, UINT, integer, integer, integer, HANDLE, ctypes.c_void_p)
    _signature(user32.DestroyMenu, BOOL, HANDLE)
    _signature(user32.GetCursorPos, BOOL, ctypes.POINTER(POINT))
    _signature(user32.SetForegroundWindow, BOOL, HANDLE)
    _signature(
        user32.CreateIconFromResourceEx, HANDLE, ctypes.c_void_p, DWORD, BOOL, DWORD, integer, integer, UINT
    )
    _signature(user32.DestroyIcon, BOOL, HANDLE)
    _signature(shell32.Shell_NotifyIconW, BOOL, DWORD, ctypes.POINTER(NOTIFYICONDATAW))
    _signature(kernel32.GetModuleHandleW, HANDLE, text)


def _signature(function, restype, *argtypes) -> None:
    function.restype = restype
    function.argtypes = list(argtypes)
