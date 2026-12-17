//! Chrome DevTools Protocol client for 127.0.0.1, just enough to evaluate an expression.

use std::fmt;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

use serde_json::{json, Value};
use tungstenite::Message;

pub const SOCKET_TIMEOUT: Duration = Duration::from_secs(2);
const REQUEST_ID: u64 = 1;
const HTTP_RESPONSE_LIMIT: usize = 16 * 1024 * 1024;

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
        page_paths(&body).map_err(|error| DebuggerError(format!("Cannot list windows: {error}")))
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

fn request_evaluation(port: u16, page: &str, expression: &str) -> Result<Value, String> {
    let stream = connect(port).map_err(|error| error.to_string())?;
    let address = format!("ws://127.0.0.1:{port}{page}");
    let (mut socket, _) =
        tungstenite::client::client(address.as_str(), stream).map_err(|error| error.to_string())?;
    let request = json!({
        "id": REQUEST_ID,
        "method": "Runtime.evaluate",
        "params": {"expression": expression, "returnByValue": true},
    });
    socket
        .send(Message::text(request.to_string()))
        .map_err(|error| error.to_string())?;
    loop {
        let payload = match socket.read().map_err(|error| error.to_string())? {
            Message::Text(text) => text.as_bytes().to_vec(),
            Message::Binary(data) => data.to_vec(),
            Message::Close(_) => return Err("The debugging port closed the connection".to_owned()),
            Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => continue,
        };
        let reply: Value = serde_json::from_slice(&payload).map_err(|error| error.to_string())?;
        if reply.get("id").and_then(Value::as_u64) == Some(REQUEST_ID) {
            return Ok(reply);
        }
    }
}
