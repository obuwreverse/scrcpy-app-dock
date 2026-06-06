use crate::notification::NotificationStore;
use parking_lot::Mutex;
use serde::Deserialize;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

pub const SMS_BRIDGE_PORT: u16 = 27183;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IncomingSms {
    device_serial: Option<String>,
    app_label: Option<String>,
    body: String,
}

pub fn start_sms_bridge(store: Arc<Mutex<NotificationStore>>) {
    thread::spawn(move || {
        let Ok(listener) = TcpListener::bind(("127.0.0.1", SMS_BRIDGE_PORT)) else {
            return;
        };

        for stream in listener.incoming().flatten() {
            handle_stream(stream, &store);
        }
    });
}

fn handle_stream(mut stream: TcpStream, store: &Arc<Mutex<NotificationStore>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));

    let Ok(request) = read_http_request(&mut stream) else {
        let _ = write_response(&mut stream, 400, "bad request");
        return;
    };

    if !request.headers.starts_with("POST /sms ") {
        let _ = write_response(&mut stream, 404, "not found");
        return;
    }

    match serde_json::from_slice::<IncomingSms>(&request.body) {
        Ok(message) if !message.body.trim().is_empty() => {
            store.lock().push(
                message
                    .device_serial
                    .unwrap_or_else(|| "android-device".to_string()),
                message.app_label.or_else(|| Some("短信".to_string())),
                message.body,
            );
            let _ = write_response(&mut stream, 200, "ok");
        }
        _ => {
            let _ = write_response(&mut stream, 400, "bad request");
        }
    }
}

struct HttpRequest {
    headers: String,
    body: Vec<u8>,
}

fn read_http_request(stream: &mut TcpStream) -> std::io::Result<HttpRequest> {
    let mut buffer = Vec::new();
    let mut chunk = [0_u8; 1024];
    let header_end;

    loop {
        let read = stream.read(&mut chunk)?;
        if read == 0 {
            return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof));
        }
        buffer.extend_from_slice(&chunk[..read]);

        if let Some(position) = find_header_end(&buffer) {
            header_end = position;
            break;
        }
    }

    let headers = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let content_length = content_length(&headers).unwrap_or(0);
    let body_start = header_end + 4;

    while buffer.len() < body_start + content_length {
        let read = stream.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..read]);
    }

    Ok(HttpRequest {
        headers,
        body: buffer[body_start..buffer.len().min(body_start + content_length)].to_vec(),
    })
}

fn find_header_end(buffer: &[u8]) -> Option<usize> {
    buffer.windows(4).position(|window| window == b"\r\n\r\n")
}

fn content_length(headers: &str) -> Option<usize> {
    headers.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("content-length")
            .then(|| value.trim().parse().ok())
            .flatten()
    })
}

fn write_response(stream: &mut TcpStream, status: u16, body: &str) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        _ => "Internal Server Error",
    };
    write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}
