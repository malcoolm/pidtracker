//! Minimální klient `safaridriver` (W3C WebDriver přes HTTP) pro `cargo xtask vozovy-park`
//! a `cargo xtask e2e`. Stránky načítá skutečné Safari (u vozového parku tak ochranu webu
//! dokončí prohlížeč sám).

use std::net::TcpListener;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

pub struct Safari {
    child: Child,
    agent: ureq::Agent,
    base: String,
    session: String,
}

/// PID běžícího `safaridriver` (0 = žádný), aby ho šlo ukončit i z obsluhy Ctrl+C / SIGTERM.
static DRIVER_PID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Ukončí běžící `safaridriver` (tím skončí i session Safari); volá se při přerušení.
pub fn kill_driver() {
    let pid = DRIVER_PID.swap(0, std::sync::atomic::Ordering::SeqCst);
    if pid != 0 {
        let _ = Command::new("kill").arg(pid.to_string()).status();
    }
}

const ENABLE_HINT: &str = "Zapni v Safari: Nastavení → Pro pokročilé → Zobrazit funkce pro vývojáře; \
menu Vývojář → Povolit vzdálenou automatizaci (nebo jednou spusť `safaridriver --enable`).";

impl Safari {
    /// Spustí `safaridriver` a založí session; `purpose` = název příkazu do chybových hlášek.
    pub fn start(purpose: &str) -> Result<Self> {
        if !cfg!(target_os = "macos") {
            bail!("{purpose} běží jen na macOS (Safari)");
        }
        let port = TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
        let child = Command::new("safaridriver")
            .args(["--port", &port.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("spuštění safaridriver")?;
        DRIVER_PID.store(child.id(), std::sync::atomic::Ordering::SeqCst);
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(120)))
            .build()
            .into();
        let base = format!("http://127.0.0.1:{port}");
        let mut safari = Safari { child, agent, base, session: String::new() };

        let deadline = Instant::now() + Duration::from_secs(10);
        while safari.agent.get(format!("{}/status", safari.base)).call().is_err() {
            if Instant::now() > deadline {
                bail!("safaridriver neodpovídá. {ENABLE_HINT}");
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let v = match safari.call("POST", "/session", Some(json!({"capabilities": {"alwaysMatch": {"browserName": "safari"}}}))) {
            Ok(v) => v,
            Err(e) => bail!("založení session Safari selhalo: {e:#}\n{}", classify_session_error(&format!("{e:#}"))),
        };
        safari.session = v["sessionId"].as_str().context("odpověď bez sessionId")?.to_string();
        Ok(safari)
    }

    /// Volání WebDriveru; vrací pole `value` odpovědi, chybu WebDriveru převede na `Err`.
    fn call(&self, method: &str, path: &str, body: Option<Value>) -> Result<Value> {
        let url = format!("{}{path}", self.base);
        let resp = match (method, body) {
            ("POST", b) => self.agent.post(&url).send_json(b.unwrap_or_else(|| json!({}))),
            ("DELETE", _) => self.agent.delete(&url).call(),
            _ => self.agent.get(&url).call(),
        }
        .with_context(|| format!("{method} {path}"))?;
        let status = resp.status();
        let v: Value = resp.into_body().read_json().with_context(|| format!("{method} {path}: odpověď"))?;
        if !status.is_success() {
            bail!("{method} {path}: HTTP {status}: {}", v["value"]["message"].as_str().unwrap_or("?"));
        }
        Ok(v["value"].clone())
    }

    pub fn get(&self, url: &str) -> Result<()> {
        self.call("POST", &format!("/session/{}/url", self.session), Some(json!({ "url": url })))?;
        Ok(())
    }

    pub fn source(&self) -> Result<String> {
        let v = self.call("GET", &format!("/session/{}/source", self.session), None)?;
        Ok(v.as_str().context("zdroj stránky není text")?.to_string())
    }
}

impl Safari {
    fn path(&self, p: &str) -> String {
        format!("/session/{}{p}", self.session)
    }

    pub fn set_window(&self, w: u32, h: u32) -> Result<()> {
        self.call("POST", &self.path("/window/rect"), Some(json!({ "width": w, "height": h })))?;
        Ok(())
    }

    /// Nejdelší doba asynchronního skriptu (`exec_async`).
    pub fn set_script_timeout(&self, t: Duration) -> Result<()> {
        self.call("POST", &self.path("/timeouts"), Some(json!({ "script": t.as_millis() as u64 })))?;
        Ok(())
    }

    /// Spustí JavaScript (tělo funkce, hodnotu vrací `return`).
    pub fn exec(&self, js: &str) -> Result<Value> {
        self.call("POST", &self.path("/execute/sync"), Some(json!({ "script": js, "args": [] })))
    }

    /// Spustí asynchronní JavaScript; výsledek předá voláním `done(v)`.
    pub fn exec_async(&self, js: &str) -> Result<Value> {
        let script = format!("const done = arguments[arguments.length - 1];\n{js}");
        self.call("POST", &self.path("/execute/async"), Some(json!({ "script": script, "args": [] })))
    }

    /// Čeká, až JavaScriptová podmínka platí; po `timeout` chyba s textem podmínky.
    pub fn wait_until(&self, js_condition: &str, timeout: Duration) -> Result<()> {
        let deadline = Instant::now() + timeout;
        loop {
            if self.exec(&format!("return !!({js_condition});"))?.as_bool() == Some(true) {
                return Ok(());
            }
            if Instant::now() > deadline {
                bail!("nedočkal jsem se ({} s): {js_condition}", timeout.as_secs());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Snímek viditelné části okna jako PNG.
    pub fn screenshot(&self) -> Result<Vec<u8>> {
        let v = self.call("GET", &self.path("/screenshot"), None)?;
        base64_decode(v.as_str().context("snímek není text")?).context("snímek není platné base64")
    }
}

/// Dekóduje standardní base64 (s `=` na konci); neplatný vstup = `None`.
pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let bytes: Vec<u8> = s.bytes().filter(|c| !c.is_ascii_whitespace()).collect();
    let data = bytes.strip_suffix(b"==").or_else(|| bytes.strip_suffix(b"=")).unwrap_or(&bytes);
    let mut out = Vec::with_capacity(data.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for &c in data {
        acc = (acc << 6) | u32::from(val(c)?);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// Rada k chybě založení session: obsazené Safari, nepovolená automatizace, jinak obecná.
pub fn classify_session_error(msg: &str) -> &'static str {
    let lower = msg.to_lowercase();
    if lower.contains("already paired") {
        "Safari už ovládá jiný program (jiná WebDriver session) – zavři ho a spusť znovu."
    } else if lower.contains("remote automation") || lower.contains("automation") && lower.contains("enable") {
        ENABLE_HINT
    } else {
        "safaridriver neodpověděl, jak čekáme – zkus to znovu; pokud se to opakuje, zavři Safari."
    }
}

impl Drop for Safari {
    fn drop(&mut self) {
        if !self.session.is_empty() {
            let _ = self.call("DELETE", &format!("/session/{}", self.session), None);
        }
        DRIVER_PID.store(0, std::sync::atomic::Ordering::SeqCst);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_decodes_png_header() {
        assert_eq!(base64_decode("iVBORw0KGgo=").unwrap(), b"\x89PNG\r\n\x1a\n");
        assert_eq!(base64_decode("TWFu").unwrap(), b"Man");
        assert_eq!(base64_decode("TWE=").unwrap(), b"Ma");
        assert!(base64_decode("T$E=").is_none());
    }

    #[test]
    fn classify_session_error_busy_vs_disabled() {
        assert!(classify_session_error("Could not create a session: The Safari instance is already paired with another WebDriver session.").contains("jiný program"));
        assert!(classify_session_error("You must enable 'Allow remote automation'").contains("Povolit vzdálenou automatizaci"));
        assert!(!classify_session_error("POST /session: connection reset").contains("Povolit vzdálenou automatizaci"));
    }
}
