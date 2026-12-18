//! The tray window, its notification area icon and menu, and the other shell calls.

use std::cell::Cell;
use std::io;
use std::time::Duration;

use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, POINT,
    WPARAM,
};
use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::Shell::{
    NIF_GUID, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_INFO, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFYICON_VERSION_4, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, FindWindowW, GWLP_USERDATA,
    GetCursorPos, GetMessageW, GetWindowLongPtrW, HICON, HMENU, IsWindow, KillTimer,
    MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_STRING, MSG,
    MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW,
    SM_CXSMICON, SetForegroundWindow, SetTimer, SetWindowLongPtrW, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, UnregisterClassW, WM_APP, WM_CLOSE,
    WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_NULL, WM_TIMER, WNDCLASSEXW,
};
use windows_sys::core::GUID;

use crate::tray::{Action, Choice, Event, Menu, Shell, UpdateItem, opens_menu};

const CLASS_NAME: &str = "Dongleless.Tray";
/// What the notification area sends for mouse events over the icon.
const TRAY_MESSAGE: u32 = WM_APP;
const REFRESH_MESSAGE: u32 = WM_APP + 1;
const STOP_MESSAGE: u32 = WM_APP + 2;
const ICON_ID: u32 = 1;
/// Keeps the user's choice of where the icon sits across updates.
const ICON_GUID: GUID = GUID::from_u128(0x6d0f4c2a_93b1_4e57_a8c4_1f7e2b9d5a30);
/// Posted by a second Dongleless so the running one can tell the user where it is.
const SECOND_INSTANCE_MESSAGE: &str = "Dongleless.SecondInstance";
const RETRY_TIMER: usize = 1;
const QUIT_ITEM: usize = 1;
const UPDATE_ITEM: usize = 2;
/// The id of the first Language submenu entry; the others follow it, above the ids before.
const FIRST_LANGUAGE_ITEM: usize = 100;
const ICON_RESOURCE_VERSION: u32 = 0x0003_0000;
/// Where the Language choice is saved under HKEY_CURRENT_USER; Setup writes it too.
const SETTINGS_KEY: &str = r"Software\Dongleless";
const LANGUAGE_VALUE: &str = "Language";
/// Far longer than any Locale tag.
const LANGUAGE_CAPACITY: usize = 64;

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

/// The saved Language choice, or `None` when there is none or it cannot be read.
pub fn saved_language() -> Option<String> {
    let (key, value) = (wide(SETTINGS_KEY), wide(LANGUAGE_VALUE));
    let mut data = [0u16; LANGUAGE_CAPACITY];
    let mut size = std::mem::size_of_val(&data) as u32;
    // SAFETY: the names are NUL-terminated, a null type pointer is allowed, and `data` holds
    // the `size` writable bytes that the call is told about.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    match status {
        ERROR_SUCCESS => {
            let text = data.split(|&unit| unit == 0).next().unwrap_or_default();
            Some(String::from_utf16_lossy(text))
        }
        ERROR_FILE_NOT_FOUND => None,
        error => {
            let error = io::Error::from_raw_os_error(error as i32);
            log::warn!("Cannot read the Language choice: {error}");
            None
        }
    }
}

/// Saves the Language choice, or deletes it with `None` so that Windows is followed.
pub fn save_language(tag: Option<&str>) -> io::Result<()> {
    let (key, value) = (wide(SETTINGS_KEY), wide(LANGUAGE_VALUE));
    let status = match tag {
        Some(tag) => {
            let data = wide(tag);
            let size = std::mem::size_of_val(data.as_slice()) as u32;
            // SAFETY: the names are NUL-terminated and `data` holds the `size` readable bytes,
            // its NUL included.
            unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    value.as_ptr(),
                    REG_SZ,
                    data.as_ptr().cast(),
                    size,
                )
            }
        }
        // SAFETY: the names are NUL-terminated and outlive the call.
        None => unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr()) },
    };
    match status {
        ERROR_SUCCESS => Ok(()),
        ERROR_FILE_NOT_FOUND if tag.is_none() => Ok(()),
        error => Err(io::Error::from_raw_os_error(error as i32)),
    }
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

/// The number of the running Windows build, such as 22631.
pub fn windows_build() -> u32 {
    // SAFETY: OSVERSIONINFOW is plain data, for which all zero bytes are valid.
    let mut version: OSVERSIONINFOW = unsafe { std::mem::zeroed() };
    version.dwOSVersionInfoSize = std::mem::size_of::<OSVERSIONINFOW>() as u32;
    // SAFETY: `version` is writable and its size is set.
    unsafe { RtlGetVersion(&mut version) };
    version.dwBuildNumber
}

/// Lets a program without a console of its own print to the one it was started from. Fails
/// harmlessly when there is none.
pub fn attach_parent_console() {
    // SAFETY: AttachConsole takes a plain value.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

fn second_instance_message() -> u32 {
    let name = wide(SECOND_INSTANCE_MESSAGE);
    // SAFETY: `name` is a NUL-terminated UTF-16 string.
    unsafe { RegisterWindowMessageW(name.as_ptr()) }
}

/// The tray of this user as another Dongleless process sees it.
pub struct WindowsTray;

impl WindowsTray {
    /// Tells a running tray that Dongleless was opened again; `false` without one.
    pub fn announce_second_instance(&self) -> bool {
        let window = tray_window();
        // SAFETY: posting takes plain values and fails harmlessly once the window is gone.
        !window.is_null() && unsafe { PostMessageW(window, second_instance_message(), 0, 0) } != 0
    }
}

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
    icon: IconState,
    taskbar_created: u32,
    second_instance: u32,
}

/// What is remembered about the notification area icon between calls.
struct IconState {
    handle: Cell<HICON>,
    /// Windows refuses the GUID of an unsigned program that has moved, so the icon may be
    /// known by its window and number instead.
    by_guid: Cell<bool>,
    version_4: Cell<bool>,
    /// Where the menu opens, as version 4 reports it.
    anchor: Cell<Option<POINT>>,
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
        let taskbar = wide("TaskbarCreated");
        // SAFETY: `taskbar` is a NUL-terminated UTF-16 string.
        let taskbar_created = unsafe { RegisterWindowMessageW(taskbar.as_ptr()) };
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
            icon: IconState {
                handle: Cell::new(std::ptr::null_mut()),
                by_guid: Cell::new(true),
                version_4: Cell::new(false),
                anchor: Cell::new(None),
            },
            taskbar_created,
            second_instance: second_instance_message(),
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
        let icon = self.context.icon.handle.replace(std::ptr::null_mut());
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
        let mut shell = WindowShell {
            window,
            icon: &self.icon,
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
            TRAY_MESSAGE => {
                let version_4 = context.icon.version_4.get();
                opens_menu(version_4, lparam as u32 & 0xffff).then(|| {
                    // Version 4 reports where the icon was used, also by keyboard.
                    context.icon.anchor.set(version_4.then(|| POINT {
                        x: i32::from(wparam as u16 as i16),
                        y: i32::from((wparam >> 16) as u16 as i16),
                    }));
                    Event::MenuRequested
                })
            }
            WM_TIMER if wparam == RETRY_TIMER => {
                // SAFETY: the window is ours; a timer that is gone is ignored.
                unsafe { KillTimer(window, RETRY_TIMER) };
                Some(Event::RetryDue)
            }
            // The small icon may have another size now.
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
            _ if message == context.second_instance => Some(Event::SecondInstance),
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

struct WindowShell<'a> {
    window: HWND,
    icon: &'a IconState,
}

impl WindowShell<'_> {
    /// The data that names our icon, by GUID or by window and number.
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

    /// Adds the icon by its GUID, or without it when Windows refuses that.
    fn add(&self, mut fill: impl FnMut(&mut NOTIFYICONDATAW)) -> bool {
        for by_guid in [true, false] {
            let mut data = self.icon_data(by_guid);
            // An icon left by a process that was killed would make the add fail.
            Self::send(NIM_DELETE, &data);
            fill(&mut data);
            if Self::send(NIM_ADD, &data) {
                self.icon.by_guid.set(by_guid);
                let mut version = self.icon_data(by_guid);
                version.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                let version_4 = Self::send(NIM_SETVERSION, &version);
                self.icon.version_4.set(version_4);
                return true;
            }
            // Windows may have added it after giving up waiting for Explorer.
            Self::send(NIM_DELETE, &self.icon_data(by_guid));
        }
        false
    }
}

/// Copies `text` into a fixed field, cut to leave its terminating zero.
fn copy_text(field: &mut [u16], text: &str) {
    let room = field.len() - 1;
    field.fill(0);
    for (unit, value) in field[..room].iter_mut().zip(text.encode_utf16()) {
        *unit = value;
    }
}

/// An icon of the size written in the header of `image`, the bitmap of an icon file.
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

/// Adds the Language submenu to `menu`, which destroys it along with itself.
fn append_language_menu(menu: HMENU, texts: &Menu<'_>) {
    // SAFETY: CreatePopupMenu takes nothing and returns a menu we own, or null.
    let submenu = unsafe { CreatePopupMenu() };
    if submenu.is_null() {
        log::error!("{}", failure("Cannot create the Language menu"));
        return;
    }
    for (id, language) in (FIRST_LANGUAGE_ITEM..).zip(texts.languages) {
        let label = wide(language.label);
        let check = if language.checked { MF_CHECKED } else { 0 };
        // SAFETY: the menu is ours and the label is NUL-terminated; Windows copies it.
        unsafe { AppendMenuW(submenu, MF_STRING | check, id, label.as_ptr()) };
    }
    let title = wide(texts.language_title);
    // SAFETY: both menus are ours and the title is NUL-terminated.
    if unsafe { AppendMenuW(menu, MF_POPUP, submenu as usize, title.as_ptr()) } == 0 {
        log::error!("{}", failure("Cannot add the Language menu"));
        // SAFETY: the submenu is ours and no menu took it.
        unsafe { DestroyMenu(submenu) };
    }
}

impl Shell for WindowShell<'_> {
    fn icon_size(&self) -> u32 {
        // SAFETY: both calls take plain values; the window is ours.
        let side = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForWindow(self.window)) };
        u32::try_from(side).unwrap_or(0).clamp(16, 255)
    }

    fn show_icon(&mut self, action: Action, image: &[u8], tooltip: &str) -> bool {
        let Some(icon) = create_icon(image) else {
            log::error!("{}", failure("Cannot create the tray icon"));
            return false;
        };
        let previous = self.icon.handle.replace(icon);
        let fill = |data: &mut NOTIFYICONDATAW| {
            data.uFlags |= NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
            data.uCallbackMessage = TRAY_MESSAGE;
            data.hIcon = icon;
            copy_text(&mut data.szTip, tooltip);
        };
        let shown = match action {
            Action::Add => self.add(fill),
            Action::Modify => {
                let mut data = self.icon_data(self.icon.by_guid.get());
                fill(&mut data);
                Self::send(NIM_MODIFY, &data)
            }
        };
        if !previous.is_null() {
            // SAFETY: the previous icon was created by us and is replaced.
            unsafe { DestroyIcon(previous) };
        }
        shown
    }

    fn retry_after(&mut self, delay: Duration) {
        let milliseconds = u32::try_from(delay.as_millis()).unwrap_or(u32::MAX);
        // SAFETY: the window is ours; setting the same timer again replaces it.
        if unsafe { SetTimer(self.window, RETRY_TIMER, milliseconds, None) } == 0 {
            log::error!("{}", failure("Cannot schedule the tray icon"));
        }
    }

    fn notify(&mut self, title: &str, body: &str) -> bool {
        let mut data = self.icon_data(self.icon.by_guid.get());
        data.uFlags |= NIF_INFO | NIF_SHOWTIP;
        data.dwInfoFlags = NIIF_INFO;
        copy_text(&mut data.szInfoTitle, title);
        copy_text(&mut data.szInfo, body);
        Self::send(NIM_MODIFY, &data)
    }

    fn remove(&mut self) {
        Self::send(NIM_DELETE, &self.icon_data(self.icon.by_guid.get()));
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
        let mut cursor: POINT = self.icon.anchor.take().unwrap_or_default();
        let anchored = cursor.x != 0 || cursor.y != 0;
        // Without the foreground and the empty message the menu does not close when
        // clicking away.
        // SAFETY: the menu and window are ours, the strings are NUL-terminated and
        // `cursor` is a writable POINT. The menu is destroyed once.
        let chosen = unsafe {
            AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, status.as_ptr());
            if let Some((text, flags)) = &update {
                AppendMenuW(menu, *flags, UPDATE_ITEM, text.as_ptr());
            }
            append_language_menu(menu, menu_texts);
            AppendMenuW(menu, MF_STRING, QUIT_ITEM, quit.as_ptr());
            if !anchored {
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
            Ok(item) => item
                .checked_sub(FIRST_LANGUAGE_ITEM)
                .and_then(|index| menu_texts.languages.get(index))
                .map(|language| Choice::Language(language.tag)),
            Err(_) => None,
        }
    }
}
