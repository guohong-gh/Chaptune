use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const LISTEN: &str = "127.0.0.1:8790";
const UPSTREAM: &str = "http://127.0.0.1:8791/data";
const MAX_CONCURRENT: usize = 4;
const CHUNK: usize = 8 * 1024;

fn main() {
    let listener = TcpListener::bind(LISTEN).expect("bind");
    let active = Arc::new(AtomicUsize::new(0));
    let total = Arc::new(AtomicUsize::new(0));
    println!("proxy listening on {LISTEN}, upstream {UPSTREAM}");
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let active = active.clone();
        let total = total.clone();
        thread::spawn(move || handle(stream, active, total));
    }
}

fn handle(mut client: TcpStream, active: Arc<AtomicUsize>, total: Arc<AtomicUsize>) {
    let _ = client.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = client.set_write_timeout(Some(Duration::from_secs(5)));
    let mut buf = [0u8; 4096];
    let n = match client.read(&mut buf) {
        Ok(n) if n > 0 => n,
        _ => return,
    };
    let req = String::from_utf8_lossy(&buf[..n]);
    let mut lines = req.lines();
    let request_line = lines.next().unwrap_or("");
    if !request_line.starts_with("GET ") {
        let _ = client.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    }
    let range = lines
        .find_map(|l| l.strip_prefix("Range: "))
        .map(str::trim);
    let current = active.fetch_add(1, Ordering::SeqCst) + 1;
    if current > MAX_CONCURRENT {
        active.fetch_sub(1, Ordering::SeqCst);
        let body = b"too many concurrent streams";
        let _ = write!(client, "HTTP/1.1 429 Too Many Requests\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
        let _ = client.write_all(body);
        println!("rejected concurrent={current}");
        return;
    }
    println!("accepted concurrent={current} range={range:?}");
    let started = Instant::now();
    let mut upstream_req = ureq::get(UPSTREAM);
    if let Some(r) = range {
        upstream_req = upstream_req.set("Range", r);
    }
    let resp = match upstream_req.call() {
        Ok(r) => r,
        Err(e) => {
            let _ = write!(client, "HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            println!("upstream_error {e}");
            active.fetch_sub(1, Ordering::SeqCst);
            return;
        }
    };
    let status = resp.status();
    let headers = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: application/octet-stream\r\nTransfer-Encoding: chunked\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        resp.status_text()
    );
    if client.write_all(headers.as_bytes()).is_err() {
        active.fetch_sub(1, Ordering::SeqCst);
        return;
    }
    let mut reader = resp.into_reader();
    let mut chunk = vec![0u8; CHUNK];
    let mut bytes: u64 = 0;
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                let hdr = format!("{n:x}\r\n");
                if client.write_all(hdr.as_bytes()).is_err() || client.write_all(&chunk[..n]).is_err() || client.write_all(b"\r\n").is_err() {
                    println!("client_disconnect bytes={bytes}");
                    break;
                }
                bytes += n as u64;
                total.fetch_add(n, Ordering::Relaxed);
            }
            Err(e) => {
                println!("upstream_read_error {e}");
                break;
            }
        }
    }
    let _ = client.write_all(b"0\r\n\r\n");
    println!("finished bytes={bytes} ms={} active_before={current}", started.elapsed().as_millis());
    active.fetch_sub(1, Ordering::SeqCst);
}
