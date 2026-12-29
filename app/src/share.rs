//! Hands one export to a phone over this PC's own Wi-Fi. Nothing goes to the internet: the app
//! answers on its local address, only for a link with a random key, and only while the QR window is
//! open.

use qrcodegen::{QrCode, QrCodeEcc};
use sheetdash_core::Lang;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long a link works if the window is left open.
pub const MINUTES: u64 = 10;

pub struct File {
    pub bytes: Vec<u8>,
    pub name: String,
    pub mime: &'static str,
}

/// A link that is being answered. Dropping it closes it.
pub struct Sharing {
    stop: Arc<AtomicBool>,
}

impl Drop for Sharing {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// This PC's address on the local network. Connecting a UDP socket sends nothing; it only asks
/// Windows which adapter would be used.
fn local_address() -> Option<Ipv4Addr> {
    ["192.168.1.1:9", "10.0.0.1:9", "172.16.0.1:9", "192.0.2.1:9"].iter().find_map(|target| {
        let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
        socket.connect(target).ok()?;
        match socket.local_addr().ok()?.ip() {
            // Only a home or office network: never an address the internet can reach.
            IpAddr::V4(ip) if ip.is_private() => Some(ip),
            _ => None,
        }
    })
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The first thing the phone shows: look at it, or keep it.
fn landing(file: &File, key: &str, lang: Lang) -> Vec<u8> {
    let (dir, view, keep, note) = match lang {
        Lang::En => ("ltr", "View", "Save to this phone", "Sent straight from your PC over Wi-Fi."),
        Lang::Ar => ("rtl", "عرض", "حفظ على هذا الهاتف", "أُرسل مباشرة من جهازك عبر الواي فاي."),
    };
    format!(
        r#"<!doctype html><html dir="{dir}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>sheet-dash</title>
<style>body{{margin:0;min-height:100vh;display:grid;place-content:center;gap:14px;padding:24px;background:#10181d;color:#f4efe2;font:16px/1.5 system-ui,sans-serif;text-align:center}}
h1{{font-size:22px;margin:0;overflow-wrap:anywhere}}a{{display:block;padding:14px 28px;background:#e3a93c;color:#1c2b33;font-weight:700;text-decoration:none}}
a+a{{background:#2f3b42;color:#f4efe2}}p{{margin:0;color:#9fb0b8;font-size:14px}}</style></head>
<body><h1>{}</h1><a href="/{key}/view">{view}</a><a href="/{key}/save">{keep}</a><p>{note}</p></body></html>"#,
        escape(&file.name)
    )
    .into_bytes()
}

/// A file name for the download header: ASCII as a fallback, the real one percent-encoded.
fn disposition(name: &str) -> String {
    let plain: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || " ._-".contains(c) { c } else { '_' }).collect();
    let encoded: String = name.bytes().map(|b| if b.is_ascii_alphanumeric() || b"._-".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    format!("attachment; filename=\"{plain}\"; filename*=UTF-8''{encoded}")
}

fn answer(mut stream: TcpStream, file: &File, key: &str, lang: Lang) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));
    let mut request = Vec::new();
    let mut part = [0u8; 1024];
    while !request.windows(4).any(|w| w == b"\r\n\r\n") && request.len() < 8192 {
        match stream.read(&mut part) {
            Ok(0) | Err(_) => return,
            Ok(n) => request.extend_from_slice(&part[..n]),
        }
    }
    let line = String::from_utf8_lossy(&request);
    let mut words = line.split_whitespace();
    let (method, path) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
    let mine = format!("/{key}");
    let page;
    // Anything without the key gets the same nothing.
    let (status, mime, body, extra): (&str, &str, &[u8], String) = match path.strip_prefix(&mine).filter(|_| method == "GET") {
        Some("") => {
            page = landing(file, key, lang);
            ("200 OK", "text/html; charset=utf-8", &page, String::new())
        }
        Some("/view") => ("200 OK", file.mime, &file.bytes, String::new()),
        Some("/save") => ("200 OK", file.mime, &file.bytes, format!("Content-Disposition: {}\r\n", disposition(&file.name))),
        _ => ("404 Not Found", "text/plain", b"Not found", String::new()),
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\n{extra}Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        body.len()
    );
    if stream.write_all(head.as_bytes()).is_ok() {
        let _ = stream.write_all(body);
    }
}

fn serve(listener: TcpListener, file: File, key: String, lang: Lang, stop: Arc<AtomicBool>) {
    let file = Arc::new(file);
    let until = Instant::now() + Duration::from_secs(MINUTES * 60);
    while !stop.load(Ordering::Relaxed) && Instant::now() < until {
        match listener.accept() {
            Ok((stream, _)) => {
                let (file, key) = (file.clone(), key.clone());
                std::thread::spawn(move || answer(stream, &file, &key, lang));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

/// The QR code of a link, one string of 0s and 1s per row.
fn code(url: &str) -> Result<Vec<String>, String> {
    let qr = QrCode::encode_text(url, QrCodeEcc::Medium).map_err(|e| e.to_string())?;
    Ok((0..qr.size()).map(|y| (0..qr.size()).map(|x| if qr.get_module(x, y) { '1' } else { '0' }).collect()).collect())
}

fn start_on(address: Ipv4Addr, file: File, lang: Lang) -> Result<(Sharing, String, Vec<String>), String> {
    let listener = TcpListener::bind(SocketAddr::from((address, 0))).map_err(|e| e.to_string())?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(|e| e.to_string())?;
    let key: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let url = format!("http://{}/{key}", listener.local_addr().map_err(|e| e.to_string())?);
    let rows = code(&url)?;
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    std::thread::spawn(move || serve(listener, file, key, lang, stopped));
    Ok((Sharing { stop }, url, rows))
}

/// Starts answering with the file and returns the link and its QR code.
pub fn start(file: File, lang: Lang) -> Result<(Sharing, String, Vec<String>), String> {
    let address = local_address().ok_or_else(|| lang.pick("This PC isn't connected to a Wi-Fi or office network.", "هذا الجهاز غير متصل بشبكة واي فاي أو شبكة عمل.").to_string())?;
    start_on(address, file, lang)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(url: &str, path: &str) -> String {
        let (host, key) = url.strip_prefix("http://").unwrap().split_once('/').unwrap();
        let mut stream = TcpStream::connect(host).unwrap();
        write!(stream, "GET {} HTTP/1.1\r\nHost: x\r\n\r\n", path.replace("KEY", key)).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    #[test]
    fn only_the_link_with_the_key_gets_the_file() {
        let file = File { bytes: b"<p>secret numbers</p>".to_vec(), name: "مبيعات <1>.html".into(), mime: "text/html; charset=utf-8" };
        let (sharing, url, rows) = start_on(Ipv4Addr::LOCALHOST, file, Lang::En).unwrap();
        assert!(rows.len() >= 21 && rows.iter().all(|r| r.len() == rows.len()));
        assert!(get(&url, "/KEY").contains("Save to this phone") && get(&url, "/KEY").contains("&lt;1&gt;"));
        assert!(get(&url, "/KEY/view").ends_with("secret numbers</p>"));
        assert!(get(&url, "/KEY/save").contains("Content-Disposition: attachment"));
        for path in ["/", "/view", "/wrong/view", "/KEY/../x"] {
            let answer = get(&url, path);
            assert!(answer.starts_with("HTTP/1.1 404") && !answer.contains("secret"), "{path}");
        }
        drop(sharing);
        std::thread::sleep(Duration::from_millis(400));
        assert!(TcpStream::connect(url.strip_prefix("http://").unwrap().split('/').next().unwrap()).is_err(), "closed");
    }
}
