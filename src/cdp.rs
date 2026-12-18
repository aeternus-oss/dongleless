//! Chrome DevTools Protocol client for 127.0.0.1, just enough to evaluate an expression
//! and to ask the browser to close.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

use serde_json::{Value, json};
use tungstenite::{Message, WebSocket};

pub const SOCKET_TIMEOUT: Duration = Duration::from_secs(2);
const HTTP_RESPONSE_LIMIT: usize = 16 * 1024 * 1024;

/// One open websocket to a window, with the id of its next request.
struct Session {
    socket: WebSocket<TcpStream>,
    next_id: u64,
}

/// Why an exchange over a websocket failed.
struct Failure {
    message: String,
    timed_out: bool,
}

impl Failure {
    fn new(message: impl fmt::Display) -> Self {
        Self {
            message: message.to_string(),
            timed_out: false,
        }
    }
}

type SessionKey = (u16, String);

thread_local! {
    /// The websocket of each window, kept open across ticks. Per thread, so that
    /// `CdpDebugger` stays a plain value that any thread can use.
    static SESSIONS: RefCell<HashMap<SessionKey, Session>> = RefCell::new(HashMap::new());
}

/// The debugging port did not answer, or the page rejected an expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebuggerError(pub String);

impl fmt::Display for DebuggerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for DebuggerError {}

pub trait Debugger {
    /// The WebSocket path of every page or webview window behind the port.
    fn pages(&mut self, port: u16) -> Result<Vec<String>, DebuggerError>;
    /// The value of `expression` evaluated in the window at `page`.
    fn evaluate(&mut self, port: u16, page: &str, expression: &str)
    -> Result<Value, DebuggerError>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct CdpDebugger;

impl Debugger for CdpDebugger {
    fn pages(&mut self, port: u16) -> Result<Vec<String>, DebuggerError> {
        let body = http_get(port, "/json/list")
            .map_err(|error| DebuggerError(format!("Cannot list windows: {error}")))?;
        let paths = page_paths(&body)
            .map_err(|error| DebuggerError(format!("Cannot list windows: {error}")))?;
        // Websockets of windows that closed, or of an earlier port, are let go.
        SESSIONS.with_borrow_mut(|sessions| {
            sessions.retain(|(kept_port, page), _| *kept_port == port && paths.contains(page));
        });
        Ok(paths)
    }

    fn evaluate(
        &mut self,
        port: u16,
        page: &str,
        expression: &str,
    ) -> Result<Value, DebuggerError> {
        let reply = request_evaluation(port, page, expression)
            .map_err(|error| DebuggerError(format!("Cannot evaluate: {error}")))?;
        let outcome = reply
            .get("result")
            .ok_or_else(|| DebuggerError(format!("Cannot evaluate: no result in {reply}")))?;
        if let Some(details) = outcome.get("exceptionDetails") {
            return Err(DebuggerError(format!(
                "The page rejected the expression: {details}"
            )));
        }
        let result = outcome
            .get("result")
            .ok_or_else(|| DebuggerError(format!("Cannot evaluate: no result in {outcome}")))?;
        Ok(result.get("value").cloned().unwrap_or(Value::Null))
    }
}

fn connect(port: u16) -> std::io::Result<TcpStream> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let stream = TcpStream::connect_timeout(&address, SOCKET_TIMEOUT)?;
    stream.set_read_timeout(Some(SOCKET_TIMEOUT))?;
    stream.set_write_timeout(Some(SOCKET_TIMEOUT))?;
    Ok(stream)
}

fn http_get(port: u16, path: &str) -> Result<Vec<u8>, String> {
    let mut stream = connect(port).map_err(|error| error.to_string())?;
    let request =
        format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    stream
        .write_all(request.as_bytes())
        .map_err(|error| error.to_string())?;
    let mut received = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        if let Some(body) = complete_body(&received)? {
            return Ok(body);
        }
        let count = stream.read(&mut chunk).map_err(|error| error.to_string())?;
        if count == 0 {
            return body_at_close(&received);
        }
        received.extend_from_slice(&chunk[..count]);
        if received.len() > HTTP_RESPONSE_LIMIT {
            return Err("The response is too large".to_owned());
        }
    }
}

fn split_head(received: &[u8]) -> Option<(&[u8], &[u8])> {
    let end = received
        .windows(4)
        .position(|window| window == b"\r\n\r\n")?;
    Some((&received[..end], &received[end + 4..]))
}

fn content_length(head: &[u8]) -> Result<Option<usize>, String> {
    let head = String::from_utf8_lossy(head);
    for line in head.split("\r\n").skip(1) {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if name.trim().eq_ignore_ascii_case("content-length") {
            return value
                .trim()
                .parse()
                .map(Some)
                .map_err(|_| format!("Bad Content-Length: {value}"));
        }
    }
    Ok(None)
}

fn complete_body(received: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let Some((head, body)) = split_head(received) else {
        return Ok(None);
    };
    match content_length(head)? {
        Some(length) if body.len() >= length => Ok(Some(body[..length].to_vec())),
        _ => Ok(None),
    }
}

fn body_at_close(received: &[u8]) -> Result<Vec<u8>, String> {
    let (head, body) = split_head(received).ok_or("The response ended in its headers")?;
    match content_length(head)? {
        Some(length) if body.len() < length => Err("The response ended early".to_owned()),
        _ => Ok(body.to_vec()),
    }
}

fn page_paths(body: &[u8]) -> Result<Vec<String>, String> {
    let targets: Value = serde_json::from_slice(body).map_err(|error| error.to_string())?;
    let targets = targets.as_array().ok_or("The window list is not a list")?;
    let mut paths = Vec::new();
    for target in targets {
        let target = target.as_object().ok_or("A window is not an object")?;
        let kind = target.get("type").and_then(Value::as_str);
        if !matches!(kind, Some("page" | "webview")) {
            continue;
        }
        let Some(url) = target.get("webSocketDebuggerUrl") else {
            continue;
        };
        let url = url.as_str().ok_or("A window address is not text")?;
        // Only the path is kept, so the address in the reply cannot redirect us elsewhere.
        paths.push(url_path(url).to_owned());
    }
    Ok(paths)
}

fn url_path(url: &str) -> &str {
    let after_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    let Some(start) = after_scheme.find('/') else {
        return "";
    };
    let path = &after_scheme[start..];
    let end = path.find(['?', '#']).unwrap_or(path.len());
    &path[..end]
}

/// Asks the browser behind `port` to close itself; `Ok` once the request was delivered.
pub fn close_browser(port: u16) -> Result<(), DebuggerError> {
    let failed = |error: String| DebuggerError(format!("Cannot ask Connect to close: {error}"));
    let body = http_get(port, "/json/version").map_err(failed)?;
    let version: Value =
        serde_json::from_slice(&body).map_err(|error| failed(error.to_string()))?;
    let url = version
        .get("webSocketDebuggerUrl")
        .and_then(Value::as_str)
        .ok_or_else(|| failed("no browser address".to_owned()))?;
    // Only the path is kept, so the address in the reply cannot redirect us elsewhere.
    let mut session = open_session(port, url_path(url)).map_err(|error| failed(error.message))?;
    let request = json!({"id": session.next_id, "method": "Browser.close"});
    session
        .socket
        .send(Message::text(request.to_string()))
        .map_err(|error| failed(error.to_string()))?;
    // The browser may close the socket instead of answering; the request arrived either way.
    let _ = session.socket.read();
    Ok(())
}

fn open_session(port: u16, page: &str) -> Result<Session, Failure> {
    let stream = connect(port).map_err(io_failure)?;
    let address = format!("ws://127.0.0.1:{port}{page}");
    let (socket, _) =
        tungstenite::client::client(address.as_str(), stream).map_err(Failure::new)?;
    Ok(Session { socket, next_id: 1 })
}

fn io_failure(error: std::io::Error) -> Failure {
    Failure {
        timed_out: matches!(
            error.kind(),
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
        ),
        message: error.to_string(),
    }
}

fn socket_failure(error: tungstenite::Error) -> Failure {
    match error {
        tungstenite::Error::Io(error) => io_failure(error),
        other => Failure::new(other),
    }
}

/// Evaluates over the window's kept websocket, opening a new one when there is none or
/// when the kept one was closed. A websocket that failed is never kept.
fn request_evaluation(port: u16, page: &str, expression: &str) -> Result<Value, String> {
    let key = (port, page.to_owned());
    let kept = SESSIONS.with_borrow_mut(|sessions| sessions.remove(&key));
    let reused = kept.is_some();
    let mut session = match kept {
        Some(session) => session,
        None => open_session(port, page).map_err(|failure| failure.message)?,
    };
    let reply = match evaluate_over(&mut session, expression) {
        Ok(reply) => reply,
        // A page that is slow to answer is not asked twice.
        Err(failure) if reused && !failure.timed_out => {
            session = open_session(port, page).map_err(|failure| failure.message)?;
            evaluate_over(&mut session, expression).map_err(|failure| failure.message)?
        }
        Err(failure) => return Err(failure.message),
    };
    SESSIONS.with_borrow_mut(|sessions| sessions.insert(key, session));
    Ok(reply)
}

fn evaluate_over(session: &mut Session, expression: &str) -> Result<Value, Failure> {
    let id = session.next_id;
    session.next_id += 1;
    let request = json!({
        "id": id,
        "method": "Runtime.evaluate",
        "params": {"expression": expression, "returnByValue": true},
    });
    session
        .socket
        .send(Message::text(request.to_string()))
        .map_err(socket_failure)?;
    loop {
        let payload = match session.socket.read().map_err(socket_failure)? {
            Message::Text(text) => text.as_bytes().to_vec(),
            Message::Binary(data) => data.to_vec(),
            Message::Close(_) => {
                return Err(Failure::new("The debugging port closed the connection"));
            }
            Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => continue,
        };
        let reply: Value = serde_json::from_slice(&payload).map_err(Failure::new)?;
        // Events and late replies to earlier requests share the socket and are skipped.
        if reply.get("id").and_then(Value::as_u64) == Some(id) {
            return Ok(reply);
        }
    }
}
