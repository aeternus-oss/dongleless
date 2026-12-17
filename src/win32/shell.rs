//! The tray window, its notification area icon and menu, and the other shell calls.

use std::cell::Cell;
use std::io;

use windows_sys::Win32::Foundation::{GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos,
    GetMessageW, GetWindowLongPtrW, IsWindow, MessageBoxW, PostMessageW, PostQuitMessage,
    RegisterClassExW, RegisterWindowMessageW, SetForegroundWindow, SetWindowLongPtrW,
    TrackPopupMenu, TranslateMessage, UnregisterClassW, GWLP_USERDATA, HICON, MB_ICONINFORMATION,
    MB_OK, MB_SETFOREGROUND, MF_GRAYED, MF_STRING, MSG, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, WM_APP, WM_CLOSE, WM_DESTROY, WM_NULL, WM_RBUTTONUP, WNDCLASSEXW,
};

use crate::tray::{Action, Choice, Event, Menu, Shell, UpdateItem, ICON_SIZE};

const CLASS_NAME: &str = "Dongleless.Tray";
/// What the notification area sends for mouse events over the icon.
const TRAY_MESSAGE: u32 = WM_APP;
const REFRESH_MESSAGE: u32 = WM_APP + 1;
const STOP_MESSAGE: u32 = WM_APP + 2;
const ICON_ID: u32 = 1;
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
    taskbar_created: u32,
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
            icon: Cell::new(std::ptr::null_mut()),
            taskbar_created,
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
            TRAY_MESSAGE if lparam as u32 == WM_RBUTTONUP => Some(Event::MenuRequested),
            TRAY_MESSAGE => None,
            REFRESH_MESSAGE => Some(Event::Refresh),
            WM_CLOSE => Some(Event::CloseRequested),
            WM_DESTROY => Some(Event::Destroyed),
            STOP_MESSAGE => {
                // SAFETY: the window is ours and this is its thread.
                unsafe { DestroyWindow(window) };
                return 0;
            }
            _ if message == context.taskbar_created => Some(Event::IconMissing),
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
    icon: &'a Cell<HICON>,
}

impl WindowShell<'_> {
    fn icon_data(&self) -> NOTIFYICONDATAW {
        // SAFETY: NOTIFYICONDATAW is plain data, for which all zero bytes are valid.
        let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = self.window;
        data.uID = ICON_ID;
        data
    }
}

fn create_icon(image: &[u8]) -> Option<HICON> {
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
            ICON_SIZE as i32,
            ICON_SIZE as i32,
            0,
        )
    };
    (!icon.is_null()).then_some(icon)
}

impl Shell for WindowShell<'_> {
    fn notify(&mut self, action: Action, image: &[u8], tooltip: &str) -> bool {
        let Some(icon) = create_icon(image) else {
            log::error!("{}", failure("Cannot create the tray icon"));
            return false;
        };
        let previous = self.icon.replace(icon);
        let mut data = self.icon_data();
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = TRAY_MESSAGE;
        data.hIcon = icon;
        // The last unit stays zero, so a long tooltip is cut and still terminated.
        let room = data.szTip.len() - 1;
        for (unit, value) in data.szTip[..room].iter_mut().zip(tooltip.encode_utf16()) {
            *unit = value;
        }
        let message = match action {
            Action::Add => NIM_ADD,
            Action::Modify => NIM_MODIFY,
        };
        // SAFETY: `data` is initialised and its size is set.
        let shown = unsafe { Shell_NotifyIconW(message, &data) } != 0;
        if !previous.is_null() {
            // SAFETY: the previous icon was created by us and is replaced.
            unsafe { DestroyIcon(previous) };
        }
        shown
    }

    fn remove(&mut self) {
        // SAFETY: the data names our icon and its size is set.
        unsafe { Shell_NotifyIconW(NIM_DELETE, &self.icon_data()) };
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
        let mut cursor = Default::default();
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
            GetCursorPos(&mut cursor);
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
