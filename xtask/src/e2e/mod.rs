//! Automatické testy aplikace ve skutečném Safari (`cargo xtask e2e`, #50).
//!
//! Aplikace se sestaví do `dist/`, obslouží vestavěným serverem na volném portu a Safari přes
//! `safaridriver` projde scénáře nad připravenými daty (bez přihlášení, bez Google tabulky).

pub mod scenarios;
pub mod seed;

use std::cell::{Cell, RefCell};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use chrono::{DateTime, FixedOffset};
use pid_core::ride::Ride;

use crate::webdriver::Safari;

/// Výsledek scénáře.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Pass,
    Fail(String),
    Skip(String),
}

/// Snímek a text kontrolního bodu, který má posoudit Claude.
type Review = Option<(PathBuf, String)>;

pub type Scenario = fn(&Ctx) -> Result<Outcome>;

/// Okno přibližně velikosti telefonu.
const WINDOW: (u32, u32) = (390, 844);
/// Nejdelší čekání na stav stránky.
pub const WAIT: Duration = Duration::from_secs(10);

pub struct Ctx<'a> {
    pub safari: &'a Safari,
    /// Adresa aplikace, např. `http://127.0.0.1:53211/`.
    pub base: String,
    pub out_dir: PathBuf,
    /// Sestavení obsahuje jízdní řád (jinak testy kilometrů „přeskočeno“).
    pub has_timetable: bool,
    pub now: DateTime<FixedOffset>,
    /// Simulované poruchy serveru (výpadek sítě, pomalý soubor); po každém scénáři se vrátí.
    pub faults: std::sync::Arc<crate::preview::Faults>,
    shot_no: Cell<u32>,
    review: RefCell<Review>,
}

impl<'a> Ctx<'a> {
    pub fn new(safari: &'a Safari, base: String, out_dir: PathBuf, has_timetable: bool, now: DateTime<FixedOffset>) -> Self {
        Ctx { safari, base, out_dir, has_timetable, now, faults: Default::default(), shot_no: Cell::new(0), review: RefCell::new(None) }
    }

    /// Spustí JavaScript a vrátí výsledek jako text (pro porovnání v testech).
    pub fn js_text(&self, js: &str) -> Result<String> {
        let v = self.safari.exec(js)?;
        Ok(v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))
    }

    pub fn wait(&self, js_condition: &str) -> Result<()> {
        self.safari.wait_until(js_condition, WAIT)
    }

    /// Klepne na tlačítko nebo odkaz s přesně tímto textem; chyba, když na stránce není.
    pub fn click_text(&self, text: &str) -> Result<()> {
        let t = serde_json::to_string(text)?;
        self.wait(&format!("[...document.querySelectorAll('button,a,label')].some(b => b.textContent.trim() === {t})"))?;
        self.safari.exec(&format!(
            "[...document.querySelectorAll('button,a,label')].find(b => b.textContent.trim() === {t}).click();"
        ))?;
        Ok(())
    }

    /// Přejde na obrazovku přes menu (☰), např. „Historie“, „Statistiky“, „Nastavení“.
    pub fn menu(&self, item: &str) -> Result<()> {
        self.safari.exec("document.querySelector('.topbar-btn[aria-label=\"Menu\"]').click();")?;
        self.wait("document.querySelector('nav.menu')")?;
        self.click_text(item)
    }

    /// Otevře aplikaci (volitelně s dotazem, např. `?vanoce=1`) a počká na horní lištu.
    pub fn open(&self, query: &str) -> Result<()> {
        self.safari.get(&format!("{}{query}", self.base))?;
        self.wait("document.querySelector('main.app') && !document.querySelector('.onboarding')")
    }

    /// Vloží jízdy do úložiště aplikace, otevře Historii s filtrem „Vše“ a ověří počet jízd
    /// (aplikace jízdy, které nejdou načíst, tiše zahodí).
    pub fn open_history(&self, rides: &[Ride]) -> Result<()> {
        self.safari.get(&self.base)?;
        self.wait("document.readyState === 'complete'")?;
        let r = self.safari.exec_async(&seed::seed_script(seed::ME, rides))?;
        if r.as_str() != Some("ok") {
            bail!("vložení jízd selhalo: {r}");
        }
        self.open("")?;
        self.menu("Historie")?;
        self.wait("document.querySelector('.history')")?;
        self.click_text("Vše")?;
        let expected = rides.iter().filter(|r| !r.deleted).count();
        if self.safari.wait_until(&format!("document.querySelectorAll('.ride-row').length === {expected}"), WAIT).is_err() {
            let n = self.js_text("return document.querySelectorAll('.ride-row').length")?;
            bail!("Historie ukazuje {n} jízd, čekáno {expected}");
        }
        Ok(())
    }

    /// Uloží snímek okna jako `NN-name.png`.
    pub fn shot(&self, name: &str) -> Result<PathBuf> {
        let n = self.shot_no.get() + 1;
        self.shot_no.set(n);
        let path = self.out_dir.join(format!("{n:02}-{name}.png"));
        std::fs::write(&path, self.safari.screenshot()?).with_context(|| path.display().to_string())?;
        Ok(path)
    }

    /// Snímek k posouzení Claudem s textem kontrolního bodu.
    pub fn review(&self, name: &str, checkpoint: &str) -> Result<()> {
        let path = self.shot(name)?;
        *self.review.borrow_mut() = Some((path, checkpoint.to_string()));
        Ok(())
    }
}

fn symbol(o: &Outcome) -> String {
    match o {
        Outcome::Pass => "✓".into(),
        Outcome::Fail(why) => format!("✗ – {why}"),
        Outcome::Skip(why) => format!("– přeskočeno: {why}"),
    }
}

/// Řádek na konzoli: `✓ název`, `📷 název – k posouzení`, `✗ název – důvod`, `– název – přeskočeno: důvod`.
fn console_line(name: &str, o: &Outcome, review: bool) -> String {
    match o {
        Outcome::Pass if review => format!("📷 {name} – k posouzení (report.md)"),
        Outcome::Pass => format!("✓ {name}"),
        Outcome::Fail(why) => format!("✗ {name} – {why}"),
        Outcome::Skip(why) => format!("– {name} – přeskočeno: {why}"),
    }
}

/// Markdown přehled: tabulka výsledků a pod ní snímky k posouzení.
pub fn render_report(results: &[(String, Outcome, Review)]) -> String {
    let mut out = String::from("# Automatické testy v Safari\n\n| Test | Výsledek |\n|---|---|\n");
    for (name, o, review) in results {
        // Snímek ještě nikdo neposoudil: ne ✓, ale „k posouzení“.
        let cell = if *o == Outcome::Pass && review.is_some() { "📷 k posouzení".to_string() } else { symbol(o) };
        let _ = writeln!(out, "| {name} | {} |", cell.replace('|', "\\|").replace(['\r', '\n'], " "));
    }
    let reviews: Vec<_> = results.iter().filter_map(|(n, _, r)| r.as_ref().map(|r| (n, r))).collect();
    if !reviews.is_empty() {
        out.push_str("\n## K posouzení\n\nCo má být na snímku vidět (kontrolní bod z `docs/testing-iphone.md`):\n");
        for (name, (img, text)) in reviews {
            let file = img.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            let _ = write!(out, "\n### {name}\n\n{text}\n\n![{name}]({file})\n");
        }
    }
    out
}

/// Projde scénáře nad sestavenou složkou `dist`; selhání některého = chyba (nenulový kód).
pub fn run(root: &Path, dist: &Path, has_timetable: bool) -> Result<()> {
    if !cfg!(target_os = "macos") {
        bail!("e2e běží jen na macOS (Safari)");
    }
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    let base = format!("http://{}/", listener.local_addr()?);
    let served = dist.to_path_buf();
    let faults = std::sync::Arc::new(crate::preview::Faults::default());
    let server_faults = faults.clone();
    std::thread::spawn(move || crate::preview::serve_faulty(&served, listener, server_faults));

    let now = chrono::Local::now().fixed_offset();
    let out_dir = root.join("target/e2e").join(now.format("%Y%m%d-%H%M%S").to_string());
    std::fs::create_dir_all(&out_dir)?;
    // Ctrl+C nebo ukončení jen xtask: bez úklidu by safaridriver dál držel session Safari.
    ctrlc::set_handler(|| {
        crate::webdriver::kill_driver();
        eprintln!("\npřerušeno");
        std::process::exit(130);
    })
    .context("obsluha Ctrl+C")?;
    let safari = Safari::start("e2e")?;
    safari.set_window(WINDOW.0, WINDOW.1)?;
    let ctx = Ctx { faults, ..Ctx::new(&safari, base, out_dir.clone(), has_timetable, now) };

    let mut results = Vec::new();
    for (name, scenario) in scenarios::all() {
        *ctx.review.borrow_mut() = None;
        let outcome = scenario(&ctx).unwrap_or_else(|e| Outcome::Fail(format!("{e:#}")));
        ctx.faults.offline.store(false, std::sync::atomic::Ordering::SeqCst);
        ctx.faults.clear_slow();
        let review = ctx.review.borrow_mut().take();
        println!("{}", console_line(name, &outcome, review.is_some()));
        results.push((name.to_string(), outcome, review));
    }
    drop(safari);
    let report = out_dir.join("report.md");
    std::fs::write(&report, render_report(&results))?;
    println!("\npřehled: {}", report.display());
    let failed = results.iter().filter(|(_, o, _)| matches!(o, Outcome::Fail(_))).count();
    if failed > 0 {
        bail!("{failed} testů selhalo");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_lists_outcomes_and_review_items() {
        let r = render_report(&[
            ("historie".into(), Outcome::Pass, None),
            ("km".into(), Outcome::Skip("bez jízdního řádu".into()), None),
            ("vanoce".into(), Outcome::Pass, Some(("01-vanoce.png".into(), "I – vánoční barvy a písmo".into()))),
            ("typ".into(), Outcome::Fail("čekáno SOR".into()), None),
            ("dlouhá".into(), Outcome::Fail("řádek 1\nřádek 2".into()), None),
        ]);
        assert!(r.contains("řádek 1 řádek 2"), "víceřádková chyba rozbije tabulku: {r}");
        assert!(r.contains("✓") && r.contains("✗") && r.contains("přeskočeno: bez jízdního řádu"));
        assert!(r.contains("K posouzení") && r.contains("01-vanoce.png") && r.contains("I – vánoční barvy"));
        assert!(r.contains("| vanoce | 📷 k posouzení |"), "snímek nemá být hlášen jako ✓: {r}");
    }
}
