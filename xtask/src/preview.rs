//! Lokální statický server pro `cargo xtask preview` (#43): jen `std`, bez Pythonu.

use std::net::TcpListener;
use std::path::{Path, PathBuf};

use anyhow::Result;

/// Adresa náhledu (`cargo xtask preview`).
pub const PREVIEW_ADDR: &str = "127.0.0.1:8090";

/// Jak dlouho čekat na požadavek (prohlížeč otevírá spojení do zásoby a nic nepošle).
pub const READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
/// Největší přijatý požadavek (řádek a hlavičky).
pub const MAX_REQUEST: usize = 16 * 1024;

/// `%2e` → `.`; neplatná sekvence = `None`.
fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Soubor v `dist/` pro cestu z URL; mimo `dist/`, neexistující nebo složka bez `index.html` = `None`.
pub fn resolve(dist: &Path, url_path: &str) -> Option<PathBuf> {
    let path = url_path.split(['?', '#']).next().unwrap_or("");
    let path = percent_decode(path)?;
    if path.contains('\\') || path.contains('\0') {
        return None;
    }
    let mut file = dist.to_path_buf();
    for seg in path.split('/').filter(|s| !s.is_empty()) {
        if seg == "." || seg == ".." || seg.contains(':') {
            return None;
        }
        file.push(seg);
    }
    if file.is_dir() {
        file.push("index.html");
    }
    // Ochrana i proti odkazům (symlink) ven ze složky.
    let real = file.canonicalize().ok()?;
    (real.is_file() && real.starts_with(dist.canonicalize().ok()?)).then_some(file)
}

/// `Content-Type` podle přípony (`application/wasm` je nutné pro načtení WebAssembly).
pub fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "wasm" => "application/wasm",
        "json" => "application/json",
        "webmanifest" => "application/manifest+json",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Přečte řádek požadavku a hlavičky (do prázdného řádku); `Err` = vypršel čas nebo je požadavek moc dlouhý.
fn read_head(stream: &mut std::net::TcpStream) -> Result<String, &'static str> {
    use std::io::Read;
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        match stream.read(&mut byte) {
            Ok(0) => break,
            Ok(_) => head.push(byte[0]),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                return Err("408 Request Timeout");
            }
            Err(_) => break,
        }
        if head.ends_with(b"\r\n\r\n") || head.ends_with(b"\n\n") {
            break;
        }
        if head.len() > MAX_REQUEST {
            return Err("431 Request Header Fields Too Large");
        }
    }
    Ok(String::from_utf8_lossy(&head).into_owned())
}

/// Simulované poruchy pro automatické testy (`cargo xtask e2e`, #40): výpadek sítě a pomalý soubor.
#[derive(Default)]
pub struct Faults {
    /// Spojení se zavře bez odpovědi (jako režim Letadlo).
    pub offline: std::sync::atomic::AtomicBool,
    slow: std::sync::Mutex<Option<(String, std::time::Duration)>>,
}

impl Faults {
    /// Odpověď na cestu končící `path` se zpozdí o `delay`.
    pub fn set_slow(&self, path: &str, delay: std::time::Duration) {
        *self.slow.lock().unwrap_or_else(|e| e.into_inner()) = Some((path.to_string(), delay));
    }

    pub fn clear_slow(&self) {
        *self.slow.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    fn delay_for(&self, target: &str) -> Option<std::time::Duration> {
        let path = target.split(['?', '#']).next().unwrap_or("");
        self.slow.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|(p, _)| path.ends_with(p.as_str())).map(|(_, d)| *d)
    }
}

fn respond(mut stream: std::net::TcpStream, dist: &Path, timeout: std::time::Duration, faults: &Faults) -> std::io::Result<()> {
    use std::io::Write;
    stream.set_read_timeout(Some(timeout))?;
    let head = read_head(&mut stream);
    if faults.offline.load(std::sync::atomic::Ordering::SeqCst) {
        return stream.shutdown(std::net::Shutdown::Both);
    }
    let request = head.as_deref().unwrap_or("");
    let mut parts = request.lines().next().unwrap_or("").split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
    if let Some(d) = faults.delay_for(target) {
        std::thread::sleep(d);
    }
    let text = "text/plain; charset=utf-8";
    let (status, ctype, body, allow) = match (&head, method, resolve(dist, target)) {
        (Err(status), _, _) => (*status, text, Vec::new(), false),
        (Ok(_), "", _) => return Ok(()), // spojení zavřené bez požadavku
        (Ok(_), "GET" | "HEAD", Some(f)) => ("200 OK", content_type(&f), std::fs::read(&f)?, false),
        (Ok(_), "GET" | "HEAD", None) => ("404 Not Found", text, b"nenalezeno".to_vec(), false),
        (Ok(_), _, _) => ("405 Method Not Allowed", text, Vec::new(), true),
    };
    let allow = if allow { "Allow: GET, HEAD\r\n" } else { "" };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\n{allow}Cache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    if method != "HEAD" {
        stream.write_all(&body)?;
    }
    stream.flush()?;
    // Korektní zavření: nepřečtená data od klienta by jinak způsobila reset a klient by o odpověď přišel.
    stream.shutdown(std::net::Shutdown::Write)?;
    stream.set_read_timeout(Some(std::time::Duration::from_secs(1)))?;
    let _ = std::io::copy(&mut std::io::Read::take(&mut stream, 1024 * 1024), &mut std::io::sink());
    Ok(())
}

/// Obsluhuje požadavky na soubory z `dist/` (každé spojení ve vlastním vlákně), dokud neskončí proces.
pub fn serve(dist: &Path, listener: TcpListener) -> Result<()> {
    serve_with(dist, listener, READ_TIMEOUT)
}

/// Jako `serve`, ale s řízenými poruchami (automatické testy).
pub fn serve_faulty(dist: &Path, listener: TcpListener, faults: std::sync::Arc<Faults>) -> Result<()> {
    serve_inner(dist, listener, READ_TIMEOUT, faults)
}

fn serve_with(dist: &Path, listener: TcpListener, timeout: std::time::Duration) -> Result<()> {
    serve_inner(dist, listener, timeout, std::sync::Arc::new(Faults::default()))
}

fn serve_inner(dist: &Path, listener: TcpListener, timeout: std::time::Duration, faults: std::sync::Arc<Faults>) -> Result<()> {
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let dist = dist.to_path_buf();
        let faults = faults.clone();
        std::thread::spawn(move || {
            let _ = respond(stream, &dist, timeout, &faults);
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    fn dist() -> PathBuf {
        let d = std::env::temp_dir().join(format!("pidt-preview-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("data")).unwrap();
        std::fs::write(d.join("index.html"), "<html>PID</html>").unwrap();
        std::fs::write(d.join("app.wasm"), [0u8, 97, 115, 109]).unwrap();
        std::fs::write(d.join("data/manifest.json"), "{}").unwrap();
        d
    }

    #[test]
    fn resolves_inside_dist_only() {
        let d = dist();
        assert_eq!(resolve(&d, "/"), Some(d.join("index.html")));
        assert_eq!(resolve(&d, "/data/manifest.json?v=3"), Some(d.join("data").join("manifest.json")));
        assert_eq!(resolve(&d, "/../Cargo.toml"), None);
        assert_eq!(resolve(&d, "/%2e%2e/Cargo.toml"), None);
        assert_eq!(resolve(&d, "/a\\..\\index.html"), None);
        assert_eq!(resolve(&d, "/neni.js"), None);
        assert_eq!(resolve(&d, "/data/"), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn content_types() {
        assert_eq!(content_type(Path::new("a.wasm")), "application/wasm");
        assert_eq!(content_type(Path::new("a.js")), "text/javascript; charset=utf-8");
        assert_eq!(content_type(Path::new("index.html")), "text/html; charset=utf-8");
        assert_eq!(content_type(Path::new("m.webmanifest")), "application/manifest+json");
        assert_eq!(content_type(Path::new("t.pidt")), "application/octet-stream");
    }

    fn get(addr: std::net::SocketAddr, path: &str) -> String {
        let mut s = std::net::TcpStream::connect(addr).unwrap();
        write!(s, "GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
        let mut out = Vec::new();
        s.read_to_end(&mut out).unwrap();
        String::from_utf8_lossy(&out).into_owned()
    }

    #[test]
    fn serves_files_over_http() {
        let d = dist();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let root = d.clone();
        std::thread::spawn(move || serve(&root, listener));
        let wasm = get(addr, "/app.wasm");
        assert!(wasm.starts_with("HTTP/1.1 200"), "{wasm}");
        assert!(wasm.contains("Content-Type: application/wasm"), "{wasm}");
        assert!(wasm.contains("Content-Length: 4"), "{wasm}");
        assert!(get(addr, "/").contains("<html>PID</html>"));
        assert!(get(addr, "/neni").starts_with("HTTP/1.1 404"));
        assert!(get(addr, "/../Cargo.toml").starts_with("HTTP/1.1 404"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn percent_decode_needs_two_hex_digits() {
        assert_eq!(percent_decode("%2e%2E").as_deref(), Some(".."));
        assert_eq!(percent_decode("%+e"), None);
        assert_eq!(percent_decode("%e"), None);
    }

    fn raw(addr: std::net::SocketAddr, request: &[u8]) -> String {
        let mut s = std::net::TcpStream::connect(addr).unwrap();
        s.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
        let _ = s.write_all(request);
        let mut out = Vec::new();
        let _ = s.read_to_end(&mut out);
        String::from_utf8_lossy(&out).into_owned()
    }

    fn start(timeout: std::time::Duration) -> (std::net::SocketAddr, PathBuf) {
        let d = dist();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let root = d.clone();
        std::thread::spawn(move || serve_with(&root, listener, timeout));
        (addr, d)
    }

    #[test]
    fn other_methods_get_405_with_allow() {
        let (addr, d) = start(READ_TIMEOUT);
        let r = raw(addr, b"POST / HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(r.starts_with("HTTP/1.1 405") && r.contains("Allow: GET, HEAD"), "{r}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn oversized_request_is_rejected() {
        let (addr, d) = start(READ_TIMEOUT);
        let mut req = b"GET /".to_vec();
        req.extend(std::iter::repeat_n(b'a', MAX_REQUEST + 10));
        let r = raw(addr, &req);
        assert!(r.starts_with("HTTP/1.1 431"), "{}", &r[..r.len().min(80)]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn silent_connection_is_closed_after_timeout() {
        let (addr, d) = start(std::time::Duration::from_millis(200));
        let started = std::time::Instant::now();
        let r = raw(addr, b"");
        assert!(started.elapsed() < std::time::Duration::from_secs(3), "spojení nezavřeno včas");
        assert!(r.is_empty() || r.starts_with("HTTP/1.1 408"), "{r}");
        let _ = std::fs::remove_dir_all(&d);
    }

    fn start_faulty() -> (std::net::SocketAddr, std::sync::Arc<Faults>) {
        let d = dist();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let faults = std::sync::Arc::new(Faults::default());
        let f = faults.clone();
        std::thread::spawn(move || serve_faulty(&d, listener, f));
        (addr, faults)
    }

    #[test]
    fn offline_drops_connection_without_response() {
        let (addr, faults) = start_faulty();
        assert!(get(addr, "/index.html").starts_with("HTTP/1.1 200"));
        faults.offline.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(raw(addr, b"GET /index.html HTTP/1.1\r\n\r\n"), "");
        faults.offline.store(false, std::sync::atomic::Ordering::SeqCst);
        assert!(get(addr, "/index.html").starts_with("HTTP/1.1 200"));
    }

    #[test]
    fn slow_path_is_delayed_others_not() {
        let (addr, faults) = start_faulty();
        faults.set_slow("/data/manifest.json", std::time::Duration::from_millis(600));
        let t = std::time::Instant::now();
        assert!(get(addr, "/index.html").starts_with("HTTP/1.1 200"));
        assert!(t.elapsed() < std::time::Duration::from_millis(400));
        let t = std::time::Instant::now();
        assert!(get(addr, "/data/manifest.json").starts_with("HTTP/1.1 200"));
        assert!(t.elapsed() >= std::time::Duration::from_millis(600));
        faults.clear_slow();
        let t = std::time::Instant::now();
        get(addr, "/data/manifest.json");
        assert!(t.elapsed() < std::time::Duration::from_millis(400));
    }
}
