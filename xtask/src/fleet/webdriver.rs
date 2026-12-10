//! Minimální klient `safaridriver` (W3C WebDriver přes HTTP) pro `cargo xtask vozovy-park`.
//! Stránky načítá skutečné Safari, takže ochranu webu (Websupport) dokončí prohlížeč sám.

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

const ENABLE_HINT: &str = "Zapni v Safari: Nastavení → Pro pokročilé → Zobrazit funkce pro vývojáře; \
menu Vývojář → Povolit vzdálenou automatizaci (nebo jednou spusť `safaridriver --enable`).";

impl Safari {
    pub fn start() -> Result<Self> {
        if !cfg!(target_os = "macos") {
            bail!("vozovy-park běží jen na macOS (Safari)");
        }
        let port = TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
        let child = Command::new("safaridriver")
            .args(["--port", &port.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("spuštění safaridriver")?;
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
        let v = safari
            .call("POST", "/session", Some(json!({"capabilities": {"alwaysMatch": {"browserName": "safari"}}})))
            .with_context(|| format!("založení session Safari selhalo. {ENABLE_HINT}"))?;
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

impl Drop for Safari {
    fn drop(&mut self) {
        if !self.session.is_empty() {
            let _ = self.call("DELETE", &format!("/session/{}", self.session), None);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
