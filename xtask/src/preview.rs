//! Lokální statický server pro `cargo xtask preview` (#43): jen `std`, bez Pythonu.

use std::net::TcpListener;
use std::path::{Path, PathBuf};

use anyhow::Result;

/// Adresa náhledu (`cargo xtask preview`).
pub const PREVIEW_ADDR: &str = "127.0.0.1:8090";

/// `%2e` → `.`; neplatná sekvence = `None`.
fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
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

fn respond(mut stream: std::net::TcpStream, dist: &Path) -> std::io::Result<()> {
    use std::io::{BufRead, BufReader, Write};
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request = String::new();
    reader.read_line(&mut request)?;
    // Zbytek hlaviček přečíst, ať klient nedostane reset spojení.
    let mut line = String::new();
    while reader.read_line(&mut line)? > 2 {
        line.clear();
    }
    let mut parts = request.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
    let (status, ctype, body) = match (method, resolve(dist, target)) {
        ("GET" | "HEAD", Some(f)) => ("200 OK", content_type(&f), std::fs::read(&f)?),
        ("GET" | "HEAD", None) => ("404 Not Found", "text/plain; charset=utf-8", b"nenalezeno".to_vec()),
        _ => ("405 Method Not Allowed", "text/plain; charset=utf-8", Vec::new()),
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    if method != "HEAD" {
        stream.write_all(&body)?;
    }
    stream.flush()
}

/// Obsluhuje požadavky na soubory z `dist/` (každé spojení ve vlastním vlákně), dokud neskončí proces.
pub fn serve(dist: &Path, listener: TcpListener) -> Result<()> {
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let dist = dist.to_path_buf();
        std::thread::spawn(move || {
            let _ = respond(stream, &dist);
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
}
