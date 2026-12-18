//! One HTTPS GET through WinHTTP, Windows' own HTTP stack, so the system proxy, TLS and
//! certificate store apply.
//!
//! [`get`] makes a single request and never follows a redirect: it returns the status and
//! the `Location` header, and streams the body to a sink only for a success. Which hosts are
//! allowed and how many redirects to follow is the caller's decision.

use std::fmt;
use std::io::{self, Write};
use std::time::{Duration, Instant};

/// How long each phase of a request may take, and how much body it may bring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Finding the server's address.
    pub resolve: Duration,
    /// Opening the connection, TLS included.
    pub connect: Duration,
    /// Sending the request.
    pub send: Duration,
    /// Waiting for the answer and for each part of its body.
    pub receive: Duration,
    /// Reading the whole body.
    pub total: Duration,
    /// The most body bytes accepted.
    pub max_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            resolve: Duration::from_secs(15),
            connect: Duration::from_secs(15),
            send: Duration::from_secs(30),
            receive: Duration::from_secs(30),
            total: Duration::from_secs(60),
            max_bytes: 1024 * 1024,
        }
    }
}

/// The answer to one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    /// Where a redirect points, as the server wrote it.
    pub location: Option<String>,
}

#[derive(Debug)]
pub enum HttpError {
    /// The address is not `https://host/path` without a port, user, fragment or space.
    NotHttps(String),
    /// A WinHTTP call failed with this Windows error.
    Windows { step: &'static str, code: u32 },
    /// The body passed this many bytes.
    TooLarge(u64),
    /// The request took longer than [`Limits::total`].
    TimedOut,
    /// The sink refused the body.
    Write(io::Error),
}

impl fmt::Display for HttpError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotHttps(url) => write!(formatter, "{url} is not an HTTPS address"),
            Self::Windows { step, code } => {
                write!(formatter, "{step} failed with Windows error {code}")
            }
            Self::TooLarge(limit) => write!(formatter, "the answer is larger than {limit} bytes"),
            Self::TimedOut => write!(formatter, "the answer took too long"),
            Self::Write(error) => write!(formatter, "cannot save the answer: {error}"),
        }
    }
}

impl std::error::Error for HttpError {}

/// Splits `https://host/path?query` into its host and its path with the query; `None` for
/// anything else, including a port, a user name, a fragment or a space.
pub fn split_https_url(url: &str) -> Option<(&str, &str)> {
    let scheme = url.get(..8)?;
    if !scheme.eq_ignore_ascii_case("https://") {
        return None;
    }
    let rest = &url[8..];
    let slash = rest.find('/')?;
    let (host, path) = rest.split_at(slash);
    let plain_host = !host.is_empty()
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'.');
    let plain_path = path
        .bytes()
        .all(|byte| byte.is_ascii_graphic() && byte != b'#' && byte != b'\\');
    (plain_host && plain_path).then_some((host, path))
}

/// Streams a body from `read`, which returns 0 at its end, to `sink`, and returns its size.
/// Fails once the body passes [`Limits::max_bytes`] or the time passes [`Limits::total`].
pub fn copy_body(
    mut read: impl FnMut(&mut [u8]) -> Result<usize, HttpError>,
    sink: &mut dyn Write,
    limits: &Limits,
) -> Result<u64, HttpError> {
    let started = Instant::now();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut copied: u64 = 0;
    loop {
        if started.elapsed() >= limits.total {
            return Err(HttpError::TimedOut);
        }
        let size = read(&mut buffer)?;
        if size == 0 {
            return Ok(copied);
        }
        copied += size as u64;
        if copied > limits.max_bytes {
            return Err(HttpError::TooLarge(limits.max_bytes));
        }
        sink.write_all(&buffer[..size]).map_err(HttpError::Write)?;
    }
}

#[cfg(windows)]
pub use winhttp::get;

#[cfg(windows)]
mod winhttp {
    use std::ffi::c_void;
    use std::io::Write;
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, GetLastError};
    use windows_sys::Win32::Networking::WinHttp::{
        ERROR_WINHTTP_HEADER_NOT_FOUND, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
        WINHTTP_ADDREQ_FLAG_ADD, WINHTTP_DISABLE_AUTHENTICATION, WINHTTP_DISABLE_COOKIES,
        WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_ESCAPE_DISABLE, WINHTTP_FLAG_SECURE,
        WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION,
        WINHTTP_QUERY_STATUS_CODE, WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect,
        WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData,
        WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
    };

    use super::{HttpError, Limits, Response, copy_body, split_https_url};

    const HTTPS_PORT: u16 = 443;
    const USER_AGENT: &str = concat!("Dongleless/", env!("CARGO_PKG_VERSION"));
    const ACCEPT: &str = "Accept: application/vnd.github+json, application/octet-stream";

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn last_error(step: &'static str) -> HttpError {
        // SAFETY: GetLastError only reads the calling thread's last-error value.
        let code = unsafe { GetLastError() };
        HttpError::Windows { step, code }
    }

    fn milliseconds(duration: Duration) -> i32 {
        i32::try_from(duration.as_millis()).unwrap_or(i32::MAX)
    }

    /// A WinHTTP handle, closed when dropped.
    struct Internet(*mut c_void);

    impl Internet {
        fn new(handle: *mut c_void, step: &'static str) -> Result<Self, HttpError> {
            if handle.is_null() {
                Err(last_error(step))
            } else {
                Ok(Self(handle))
            }
        }
    }

    impl Drop for Internet {
        fn drop(&mut self) {
            // SAFETY: the handle came from WinHTTP, is not null and is closed only here.
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }

    fn check(succeeded: windows_sys::core::BOOL, step: &'static str) -> Result<(), HttpError> {
        if succeeded == 0 {
            Err(last_error(step))
        } else {
            Ok(())
        }
    }

    /// Sends one GET to `url`, an `https://host/path` address, and returns its status and
    /// `Location`. Only a success's body goes to `sink`; redirects are never followed.
    pub fn get(url: &str, sink: &mut dyn Write, limits: &Limits) -> Result<Response, HttpError> {
        let (host, path) = split_https_url(url).ok_or_else(|| HttpError::NotHttps(url.into()))?;
        let (agent, host, path, get) = (wide(USER_AGENT), wide(host), wide(path), wide("GET"));
        // SAFETY: the agent is NUL-terminated and outlives the call; null proxy names let the
        // automatic proxy setting decide.
        let session = Internet::new(
            unsafe {
                WinHttpOpen(
                    agent.as_ptr(),
                    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                    std::ptr::null(),
                    std::ptr::null(),
                    0,
                )
            },
            "WinHttpOpen",
        )?;
        // SAFETY: the session handle is valid; the timeouts are plain values.
        let succeeded = unsafe {
            WinHttpSetTimeouts(
                session.0,
                milliseconds(limits.resolve),
                milliseconds(limits.connect),
                milliseconds(limits.send),
                milliseconds(limits.receive),
            )
        };
        check(succeeded, "WinHttpSetTimeouts")?;
        // SAFETY: the session handle is valid and the host is NUL-terminated.
        let connection = Internet::new(
            unsafe { WinHttpConnect(session.0, host.as_ptr(), HTTPS_PORT, 0) },
            "WinHttpConnect",
        )?;
        // SAFETY: the connection handle is valid; the verb and path are NUL-terminated and
        // outlive the call; null version, referrer and accept types take the defaults.
        let request = Internet::new(
            unsafe {
                WinHttpOpenRequest(
                    connection.0,
                    get.as_ptr(),
                    path.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    WINHTTP_FLAG_SECURE | WINHTTP_FLAG_ESCAPE_DISABLE,
                )
            },
            "WinHttpOpenRequest",
        )?;
        let disabled: u32 =
            WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
        // SAFETY: the request handle is valid and the option buffer is a u32 of the given size.
        let succeeded = unsafe {
            WinHttpSetOption(
                request.0,
                WINHTTP_OPTION_DISABLE_FEATURE,
                (&raw const disabled).cast(),
                size_of::<u32>() as u32,
            )
        };
        check(succeeded, "WinHttpSetOption")?;
        let accept = wide(ACCEPT);
        // SAFETY: the request handle is valid; -1 (u32::MAX) marks a NUL-terminated header.
        let succeeded = unsafe {
            WinHttpAddRequestHeaders(
                request.0,
                accept.as_ptr(),
                u32::MAX,
                WINHTTP_ADDREQ_FLAG_ADD,
            )
        };
        check(succeeded, "WinHttpAddRequestHeaders")?;
        // SAFETY: the request handle is valid; a GET sends no headers or body of its own.
        let succeeded = unsafe {
            WinHttpSendRequest(request.0, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0)
        };
        check(succeeded, "WinHttpSendRequest")?;
        // SAFETY: the request handle is valid and the reserved pointer must be null.
        let succeeded = unsafe { WinHttpReceiveResponse(request.0, std::ptr::null_mut()) };
        check(succeeded, "WinHttpReceiveResponse")?;
        let status = status_code(&request)?;
        let location = location(&request)?;
        if (200..300).contains(&status) {
            copy_body(|buffer| read(&request, buffer), sink, limits)?;
        }
        Ok(Response { status, location })
    }

    fn status_code(request: &Internet) -> Result<u16, HttpError> {
        let mut status: u32 = 0;
        let mut size = size_of::<u32>() as u32;
        // SAFETY: the request handle is valid; with the number flag the buffer is one u32,
        // whose size is passed; a null name and index are allowed for a standard header.
        let succeeded = unsafe {
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                std::ptr::null(),
                (&raw mut status).cast(),
                &mut size,
                std::ptr::null_mut(),
            )
        };
        check(succeeded, "WinHttpQueryHeaders")?;
        u16::try_from(status).map_err(|_| HttpError::Windows {
            step: "WinHttpQueryHeaders",
            code: status,
        })
    }

    fn location(request: &Internet) -> Result<Option<String>, HttpError> {
        let mut size: u32 = 0;
        // SAFETY: the request handle is valid; a null buffer with a zero size only asks for
        // the size in bytes, written to `size`.
        let sized = unsafe {
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_LOCATION,
                std::ptr::null(),
                std::ptr::null_mut(),
                &mut size,
                std::ptr::null_mut(),
            )
        };
        if sized != 0 {
            return Ok(None);
        }
        match last_error("WinHttpQueryHeaders") {
            HttpError::Windows { code, .. } if code == ERROR_WINHTTP_HEADER_NOT_FOUND => {
                return Ok(None);
            }
            HttpError::Windows { code, .. } if code == ERROR_INSUFFICIENT_BUFFER => {}
            error => return Err(error),
        }
        let mut text = vec![0u16; (size as usize).div_ceil(2)];
        // SAFETY: `text` holds at least `size` writable bytes, as WinHTTP asked for.
        let succeeded = unsafe {
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_LOCATION,
                std::ptr::null(),
                text.as_mut_ptr().cast(),
                &mut size,
                std::ptr::null_mut(),
            )
        };
        check(succeeded, "WinHttpQueryHeaders")?;
        text.truncate(size as usize / 2);
        Ok(Some(String::from_utf16_lossy(&text)))
    }

    fn read(request: &Internet, buffer: &mut [u8]) -> Result<usize, HttpError> {
        let wanted = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
        let mut read: u32 = 0;
        // SAFETY: the request handle is valid and `buffer` has at least `wanted` writable
        // bytes; `read` receives how many were written.
        let succeeded =
            unsafe { WinHttpReadData(request.0, buffer.as_mut_ptr().cast(), wanted, &mut read) };
        check(succeeded, "WinHttpReadData")?;
        Ok(read as usize)
    }
}
