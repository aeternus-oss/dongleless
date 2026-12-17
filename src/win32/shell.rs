//! The tray window, its notification area icon and menu, and the other shell calls.

use std::cell::Cell;
use std::io;
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Shell::{
    NIF_GUID, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_INFO, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFYICON_VERSION_4, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, FindWindowW, GWLP_USERDATA,
    GetCursorPos, GetMessageW, GetSystemMetrics, GetWindowLongPtrW, HICON, IsWindow, KillTimer,
    MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MF_GRAYED, MF_STRING, MSG, MessageBoxW,
    PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SM_CXSMICON,
    SetForegroundWindow, SetTimer, SetWindowLongPtrW, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TrackPopupMenu, TranslateMessage, UnregisterClassW, WM_APP, WM_CLOSE, WM_DESTROY,
    WM_DISPLAYCHANGE, WM_DPICHANGED, WM_NULL, WM_TIMER, WNDCLASSEXW,
};
use windows_sys::core::GUID;

use crate::tray::{Action, Choice, Event, Menu, Shell, UpdateItem, icon_event, legacy_icon_event};

const CLASS_NAME: &str = "Dongleless.Tray";
/// What the notification area sends for mouse events over the icon.
const TRAY_MESSAGE: u32 = WM_APP;
const REFRESH_MESSAGE: u32 = WM_APP + 1;
const STOP_MESSAGE: u32 = WM_APP + 2;
const ICON_ID: u32 = 1;
/// Keeps the user's choice of where the icon goes across updates.
const ICON_GUID: GUID = GUID::from_u128(0x6f1c9a52_3b7e_4d18_a0c4_8e2d5b94f7a3);
const RETRY_TIMER: usize = 1;
/// Registered with Windows, so another Dongleless process can post it to the tray window.
pub const SECOND_LAUNCH_MESSAGE: &str = "Dongleless.SecondLaunch";
const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
const QUIT_ITEM: usize = 1;
const UPDATE_ITEM: usize = 2;
const ICON_RESOURCE_VERSION: u32 = 0x0003_0000;

pub type Handler<'a> = dyn Fn(Event, &mut dyn Shell) + 'a;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn failure(what: &str) -> io::Error {
    let error = io::Error::last_os_error();
    io::Error::new(error.kind(), format!("{what}: {error}"))
}

/// The user's display languages as tags such as `pt-BR`, most preferred first.
pub fn preferred_ui_languages() -> Vec<String> {
    let (mut count, mut size) = (0u32, 0u32);
    // SAFETY: with a null buffer and a zero size, the call only writes the two valid u32s.
    let sized = unsafe {
        GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut count,
            std::ptr::null_mut(),
            &mut size,
        )
    };
    let mut names = vec![0u16; size as usize];
    // SAFETY: `names` holds `size` writable UTF-16 units; `count` and `size` are valid u32s.
    let read = sized != 0
        && unsafe {
            GetUserPreferredUILanguages(
                MUI_LANGUAGE_NAME,
                &mut count,
                names.as_mut_ptr(),
                &mut size,
            )
        } != 0;
    if !read {
        log::warn!("Cannot read the preferred languages");
        return Vec::new();
    }
    names
        .split(|&unit| unit == 0)
        .filter(|name| !name.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

/// The function `name` of an already loaded system module, for calls windows-sys only
/// offers behind features this crate does not enable.
fn system_function(module: &str, name: &str) -> Option<unsafe extern "system" fn() -> isize> {
    let module = wide(module);
    let name: Vec<u8> = name.bytes().chain(std::iter::once(0)).collect();
    // SAFETY: `module` is a NUL-terminated UTF-16 string.
    let handle = unsafe { GetModuleHandleW(module.as_ptr()) };
    if handle.is_null() {
        return None;
    }
    // SAFETY: the handle is a loaded module and `name` is NUL-terminated.
    unsafe { GetProcAddress(handle, name.as_ptr()) }
}

/// Lets a program without a console write to the one it was started from. Redirected output
/// stays where it was sent.
pub fn attach_parent_console() {
    let Some(function) = system_function("kernel32.dll", "AttachConsole") else {
        return;
    };
    // SAFETY: AttachConsole has this signature and takes a plain value. Without a parent
    // console it fails and nothing changes.
    unsafe {
        let attach: unsafe extern "system" fn(u32) -> i32 = std::mem::transmute(function);
        attach(ATTACH_PARENT_PROCESS);
    }
}

/// The build number of the running Windows, such as 22631.
pub fn windows_build() -> Option<u32> {
    /// `OSVERSIONINFOW`, which RtlGetVersion fills without the compatibility lies of
    /// GetVersionExW.
    #[repr(C)]
    struct VersionInfo {
        size: u32,
        major: u32,
        minor: u32,
        build: u32,
        platform: u32,
        service_pack: [u16; 128],
    }
    let function = system_function("ntdll.dll", "RtlGetVersion")?;
    let mut info = VersionInfo {
        size: std::mem::size_of::<VersionInfo>() as u32,
        major: 0,
        minor: 0,
        build: 0,
        platform: 0,
        service_pack: [0; 128],
    };
    // SAFETY: RtlGetVersion has this signature and writes only into `info`, whose size is set.
    let status = unsafe {
        let get: unsafe extern "system" fn(*mut VersionInfo) -> i32 = std::mem::transmute(function);
        get(&mut info)
    };
    (status == 0).then_some(info.build)
}

/// The DPI of the taskbar, which can change while the program runs.
fn taskbar_dpi() -> Option<u32> {
    let function = system_function("user32.dll", "GetDpiForWindow")?;
    let class_name = wide("Shell_TrayWnd");
    // SAFETY: the class name is NUL-terminated and a null title matches any window.
    let taskbar = unsafe { FindWindowW(class_name.as_ptr(), std::ptr::null()) };
    // SAFETY: GetDpiForWindow has this signature and returns zero for an invalid window.
    let dpi = unsafe {
        let get: unsafe extern "system" fn(HWND) -> u32 = std::mem::transmute(function);
        get(taskbar)
    };
    (dpi != 0).then_some(dpi)
}

/// The side of a notification area icon at the current DPI.
fn small_icon_size() -> u32 {
    let scaled = taskbar_dpi().and_then(|dpi| {
        let function = system_function("user32.dll", "GetSystemMetricsForDpi")?;
        // SAFETY: GetSystemMetricsForDpi has this signature and takes plain values.
        let size = unsafe {
            let get: unsafe extern "system" fn(i32, u32) -> i32 = std::mem::transmute(function);
            get(SM_CXSMICON, dpi)
        };
        (size > 0).then_some(size)
    });
    // SAFETY: GetSystemMetrics takes a plain value.
    let size = scaled.unwrap_or_else(|| unsafe { GetSystemMetrics(SM_CXSMICON) });
    u32::try_from(size).unwrap_or(0)
}

/// Creates the named mutex, which Windows releases when this process ends. Returns whether
/// there is a handle, and the last error.
pub fn create_mutex(name: &str) -> (bool, u32) {
    let name = wide(name);
    // SAFETY: `name` is a NUL-terminated UTF-16 string that outlives the call; a null
    // security descriptor is allowed. The handle is kept open for the life of the process.
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    // SAFETY: GetLastError only reads the calling thread's last-error value.
    let error = unsafe { GetLastError() };
    (!handle.is_null(), error)
}

/// The tray window of this user, found by its class.
fn tray_window() -> HWND {
    let class_name = wide(CLASS_NAME);
    // SAFETY: the class name is NUL-terminated and a null title matches any window.
    unsafe { FindWindowW(class_name.as_ptr(), std::ptr::null()) }
}

/// The tray of this user as another Dongleless process sees it.
pub struct WindowsTray;

impl crate::app::RunningTray for WindowsTray {
    fn close(&mut self) -> bool {
        let window = tray_window();
        if window.is_null() {
            return false;
        }
        // SAFETY: posting takes plain values and fails harmlessly once the window is gone.
        if unsafe { PostMessageW(window, WM_CLOSE, 0, 0) } == 0 {
            log::warn!("{}", failure("Cannot ask the tray to quit"));
        }
        true
    }

    fn is_open(&mut self) -> bool {
        !tray_window().is_null()
    }
}

/// Shows `text` in a message box titled `title` and returns once it is closed.
pub fn show_message(title: &str, text: &str) {
    let (title, text) = (wide(title), wide(text));
    // SAFETY: both strings are NUL-terminated and outlive the call; no owner window is needed.
    let shown = unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND,
        )
    };
    if shown == 0 {
        log::error!("{}", failure("Cannot show the message"));
    }
}

/// Sends requests to the tray window from any thread.
#[derive(Debug, Clone, Copy)]
pub struct Poster {
    window: isize,
}

impl Poster {
    pub fn refresh(&self) {
        self.post(REFRESH_MESSAGE);
    }

    /// Removes the icon and ends [`Window::run`].
    pub fn stop(&self) {
        self.post(STOP_MESSAGE);
    }

    fn post(&self, message: u32) {
        // SAFETY: posting takes plain values and fails harmlessly once the window is gone.
        if unsafe { PostMessageW(self.window as HWND, message, 0, 0) } == 0 {
            log::warn!("{}", failure("Cannot reach the tray window"));
        }
    }
}

/// What the window procedure needs, at a stable address while the window lives.
struct Context<'a> {
    handler: &'a Handler<'a>,
    icon: Cell<HICON>,
    /// Whether the icon was added under [`ICON_GUID`] or under its window and number.
    by_guid: Cell<bool>,
    /// Whether Windows refused version 4, so callbacks report mouse buttons.
    legacy_callbacks: Cell<bool>,
    /// Where the click or key that asked for the menu happened.
    anchor: Cell<Option<POINT>>,
    taskbar_created: u32,
    second_launch: u32,
}

/// The number Windows gives the message called `name`, the same in every process.
pub fn registered_message(name: &str) -> u32 {
    let name = wide(name);
    // SAFETY: `name` is a NUL-terminated UTF-16 string.
    unsafe { RegisterWindowMessageW(name.as_ptr()) }
}

/// The hidden window behind the tray icon. It belongs to the thread that creates it.
pub struct Window<'a> {
    window: HWND,
    instance: HINSTANCE,
    context: Box<Context<'a>>,
}

impl<'a> Window<'a> {
    /// Creates the window and asks `handler` to add the icon.
    pub fn create(handler: &'a Handler<'a>) -> io::Result<Self> {
        let class_name = wide(CLASS_NAME);
        let taskbar_created = registered_message("TaskbarCreated");
        let second_launch = registered_message(SECOND_LAUNCH_MESSAGE);
        // SAFETY: a null name asks for the module of the running executable.
        let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
        let class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_procedure),
            hInstance: instance,
            lpszClassName: class_name.as_ptr(),
            // SAFETY: WNDCLASSEXW is plain data, for which all zero bytes are valid.
            ..unsafe { std::mem::zeroed() }
        };
        // SAFETY: `class` is fully initialised and its strings outlive the call.
        if unsafe { RegisterClassExW(&class) } == 0 {
            return Err(failure("Cannot register the tray window class"));
        }
        // A hidden top-level window: a message-only one would not hear that Explorer
        // restarted.
        // SAFETY: the class is registered and both strings are NUL-terminated.
        let window = unsafe {
            CreateWindowExW(
                0,
                class_name.as_ptr(),
                class_name.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            )
        };
        if window.is_null() {
            let error = failure("Cannot create the tray window");
            // SAFETY: the class was registered above and has no window.
            unsafe { UnregisterClassW(class_name.as_ptr(), instance) };
            return Err(error);
        }
        let context = Box::new(Context {
            handler,
            icon: Cell::new(std::ptr::null_mut()),
            by_guid: Cell::new(true),
            legacy_callbacks: Cell::new(false),
            anchor: Cell::new(None),
            taskbar_created,
            second_launch,
        });
        let pointer: *const Context<'a> = &*context;
        // SAFETY: the box keeps the context in place until `drop` destroys the window.
        unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, pointer as isize) };
        context.dispatch(window, Event::IconMissing);
        Ok(Self {
            window,
            instance,
            context,
        })
    }

    pub fn poster(&self) -> Poster {
        Poster {
            window: self.window as isize,
        }
    }

    /// Handles messages until [`Poster::stop`].
    pub fn run(&self) -> io::Result<()> {
        // SAFETY: MSG is plain data, for which all zero bytes are valid.
        let mut message: MSG = unsafe { std::mem::zeroed() };
        loop {
            // SAFETY: `message` is a valid, writable MSG.
            match unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) } {
                0 => return Ok(()),
                -1 => return Err(failure("Cannot read window messages")),
                _ => {
                    // SAFETY: GetMessageW filled `message`.
                    unsafe {
                        TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                }
            }
        }
    }
}

impl Drop for Window<'_> {
    fn drop(&mut self) {
        // SAFETY: IsWindow takes any value.
        if unsafe { IsWindow(self.window) } != 0 {
            // SAFETY: the window is ours, on this thread; its context is still alive.
            unsafe { DestroyWindow(self.window) };
        }
        let icon = self.context.icon.replace(std::ptr::null_mut());
        if !icon.is_null() {
            // SAFETY: the icon was created by us and is destroyed once.
            unsafe { DestroyIcon(icon) };
        }
        let class_name = wide(CLASS_NAME);
        // SAFETY: the class name is NUL-terminated and its window is destroyed.
        unsafe { UnregisterClassW(class_name.as_ptr(), self.instance) };
    }
}

impl Context<'_> {
    fn dispatch(&self, window: HWND, event: Event) {
        let mut shell = Tray {
            window,
            context: self,
        };
        (self.handler)(event, &mut shell);
    }
}

/// Called only by Windows, on the thread that owns the window.
unsafe extern "system" fn window_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: the user data is zero or the pointer to the live context set by `create`.
    let context = unsafe {
        let pointer = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Context<'static>;
        pointer.as_ref()
    };
    if let Some(context) = context {
        let event = match message {
            // Without version 4 `wparam` is the icon's number, not an anchor.
            TRAY_MESSAGE if context.legacy_callbacks.get() => legacy_icon_event(lparam as u32),
            TRAY_MESSAGE => {
                // Version 4 puts the event in the low word and the anchor in `wparam`.
                let event = icon_event(lparam as u32 & 0xffff);
                if event.is_some() {
                    context.anchor.set(Some(POINT {
                        x: i32::from(wparam as u16 as i16),
                        y: i32::from((wparam >> 16) as u16 as i16),
                    }));
                }
                event
            }
            WM_TIMER if wparam == RETRY_TIMER => {
                // SAFETY: the window is ours; the timer fires once per request.
                unsafe { KillTimer(window, RETRY_TIMER) };
                Some(Event::Retry)
            }
            // The small icon size may have changed with the display.
            WM_DPICHANGED | WM_DISPLAYCHANGE => Some(Event::Refresh),
            REFRESH_MESSAGE => Some(Event::Refresh),
            WM_CLOSE => Some(Event::CloseRequested),
            WM_DESTROY => Some(Event::Destroyed),
            STOP_MESSAGE => {
                // SAFETY: the window is ours and this is its thread.
                unsafe { DestroyWindow(window) };
                return 0;
            }
            _ if message == context.taskbar_created => Some(Event::IconMissing),
            _ if message == context.second_launch => Some(Event::SecondLaunch),
            // SAFETY: the arguments are those Windows gave this procedure.
            _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
        };
        if let Some(event) = event {
            context.dispatch(window, event);
        }
        if message == WM_DESTROY {
            // SAFETY: PostQuitMessage takes a plain value.
            unsafe { PostQuitMessage(0) };
        }
        return 0;
    }
    // SAFETY: the arguments are those Windows gave this procedure.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// The notification area icon of the tray window.
pub struct Tray<'a> {
    window: HWND,
    context: &'a Context<'a>,
}

impl Tray<'_> {
    fn icon_data(&self, by_guid: bool) -> NOTIFYICONDATAW {
        // SAFETY: NOTIFYICONDATAW is plain data, for which all zero bytes are valid.
        let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = self.window;
        data.uID = ICON_ID;
        if by_guid {
            data.uFlags = NIF_GUID;
            data.guidItem = ICON_GUID;
        }
        data
    }

    fn send(message: u32, data: &NOTIFYICONDATAW) -> bool {
        // SAFETY: `data` is initialised and its size is set.
        unsafe { Shell_NotifyIconW(message, data) != 0 }
    }

    /// Adds the icon anew, dropping one Windows may still hold, and asks for version 4.
    fn add(&self, data: &mut NOTIFYICONDATAW) -> bool {
        Self::send(NIM_DELETE, data);
        if !Self::send(NIM_ADD, data) {
            return false;
        }
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        let versioned = Self::send(NIM_SETVERSION, data);
        self.context.legacy_callbacks.set(!versioned);
        if !versioned {
            log::warn!("Cannot set the tray icon version");
        }
        true
    }

    fn icon_message(&self, by_guid: bool, icon: HICON, tooltip: &str) -> NOTIFYICONDATAW {
        let mut data = self.icon_data(by_guid);
        data.uFlags |= NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = TRAY_MESSAGE;
        data.hIcon = icon;
        copy_cut(&mut data.szTip, tooltip);
        data
    }
}

/// Copies `text` into `buffer`, cutting it so the last unit stays zero.
fn copy_cut(buffer: &mut [u16], text: &str) {
    let room = buffer.len() - 1;
    for (unit, value) in buffer[..room].iter_mut().zip(text.encode_utf16()) {
        *unit = value;
    }
}

/// An icon from the bitmap of an icon file, which declares its width at offset 4.
fn create_icon(image: &[u8]) -> Option<HICON> {
    let side = i32::from_le_bytes(image.get(4..8)?.try_into().ok()?);
    // Windows wants the bitmap on a 4-byte boundary.
    let mut aligned = vec![0u32; image.len().div_ceil(4)];
    for (word, bytes) in aligned.iter_mut().zip(image.chunks(4)) {
        let mut four = [0; 4];
        four[..bytes.len()].copy_from_slice(bytes);
        *word = u32::from_ne_bytes(four);
    }
    // SAFETY: `aligned` holds at least `image.len()` readable bytes.
    let icon = unsafe {
        CreateIconFromResourceEx(
            aligned.as_ptr().cast(),
            image.len() as u32,
            1,
            ICON_RESOURCE_VERSION,
            side,
            side,
            0,
        )
    };
    (!icon.is_null()).then_some(icon)
}

impl Shell for Tray<'_> {
    fn icon_size(&mut self) -> u32 {
        small_icon_size()
    }

    fn show(&mut self, action: Action, image: &[u8], tooltip: &str) -> bool {
        let Some(icon) = create_icon(image) else {
            log::error!("{}", failure("Cannot create the tray icon"));
            return false;
        };
        let previous = self.context.icon.replace(icon);
        let shown = match action {
            // Windows ties a GUID to the path of an unsigned program, so a copy that moved
            // is refused; the icon is then added without one.
            Action::Add => [true, false].into_iter().any(|by_guid| {
                let added = self.add(&mut self.icon_message(by_guid, icon, tooltip));
                if added {
                    self.context.by_guid.set(by_guid);
                }
                added
            }),
            Action::Modify => {
                let data = self.icon_message(self.context.by_guid.get(), icon, tooltip);
                Self::send(NIM_MODIFY, &data)
            }
        };
        if !previous.is_null() {
            // SAFETY: the previous icon was created by us and is replaced.
            unsafe { DestroyIcon(previous) };
        }
        shown
    }

    fn retry_after(&mut self, delay: Option<Duration>) {
        let Some(delay) = delay else {
            // SAFETY: the window is ours; killing an absent timer fails harmlessly.
            unsafe { KillTimer(self.window, RETRY_TIMER) };
            return;
        };
        let milliseconds = u32::try_from(delay.as_millis()).unwrap_or(u32::MAX);
        // SAFETY: the window is ours and no callback is given.
        if unsafe { SetTimer(self.window, RETRY_TIMER, milliseconds, None) } == 0 {
            log::warn!("{}", failure("Cannot wait to show the tray icon"));
        }
    }

    fn notify(&mut self, title: &str, body: &str) -> bool {
        let mut data = self.icon_data(self.context.by_guid.get());
        data.uFlags |= NIF_INFO | NIF_SHOWTIP;
        data.dwInfoFlags = NIIF_INFO;
        copy_cut(&mut data.szInfoTitle, title);
        copy_cut(&mut data.szInfo, body);
        let shown = Self::send(NIM_MODIFY, &data);
        if !shown {
            log::warn!("Cannot show a notification");
        }
        shown
    }

    fn remove(&mut self) {
        Self::send(NIM_DELETE, &self.icon_data(self.context.by_guid.get()));
    }

    fn pick(&mut self, menu_texts: &Menu<'_>) -> Option<Choice> {
        // SAFETY: CreatePopupMenu takes nothing and returns a menu we own, or null.
        let menu = unsafe { CreatePopupMenu() };
        if menu.is_null() {
            log::error!("{}", failure("Cannot create the tray menu"));
            return None;
        }
        let (status, quit) = (wide(menu_texts.status), wide(menu_texts.quit));
        let update = menu_texts.update.map(|item| match item {
            UpdateItem::Offered(text) => (wide(text), MF_STRING),
            UpdateItem::Running(text) => (wide(text), MF_STRING | MF_GRAYED),
        });
        // The keyboard has no cursor on the icon, so the anchor Windows gave wins.
        let anchor = self.context.anchor.take();
        let mut cursor = anchor.unwrap_or_default();
        // Without the foreground and the empty message the menu does not close when
        // clicking away.
        // SAFETY: the menu and window are ours, the strings are NUL-terminated and
        // `cursor` is a writable POINT. The menu is destroyed once.
        let chosen = unsafe {
            AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, status.as_ptr());
            if let Some((text, flags)) = &update {
                AppendMenuW(menu, *flags, UPDATE_ITEM, text.as_ptr());
            }
            AppendMenuW(menu, MF_STRING, QUIT_ITEM, quit.as_ptr());
            if anchor.is_none() {
                GetCursorPos(&mut cursor);
            }
            SetForegroundWindow(self.window);
            let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
            let chosen = TrackPopupMenu(
                menu,
                flags,
                cursor.x,
                cursor.y,
                0,
                self.window,
                std::ptr::null(),
            );
            PostMessageW(self.window, WM_NULL, 0, 0);
            DestroyMenu(menu);
            chosen
        };
        match usize::try_from(chosen) {
            Ok(QUIT_ITEM) => Some(Choice::Quit),
            Ok(UPDATE_ITEM) => Some(Choice::Update),
            _ => None,
        }
    }
}
