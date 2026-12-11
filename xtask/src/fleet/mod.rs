pub mod parse;
pub mod data;

use std::path::Path;

use anyhow::{Context, Result};

/// Data vozového parku v repu (relativně ke kořeni).
pub const FLEET_CSV: &str = "data/vozovy-park.csv";
pub const FLEET_META: &str = "data/vozovy-park.meta.json";
pub const OPERATORS_CSV: &str = "data/vozovy-park-dopravci.csv";
/// Soubor pro aplikaci (relativně k `dist/`).
pub const DIST_FILE: &str = "data/vozovy-park.json";

/// Pro `cargo xtask dist`: z CSV v repu zapíše `dist/data/vozovy-park.json`; chybí-li data, přeskočí.
pub fn bundle(root: &Path, dist: &Path) -> Result<()> {
    let (csv, meta, ops) = (root.join(FLEET_CSV), root.join(FLEET_META), root.join(OPERATORS_CSV));
    if !(csv.exists() && meta.exists() && ops.exists()) {
        println!("vozový park: chybí, přeskočeno");
        return Ok(());
    }
    let rows = data::read_csv(&std::fs::read_to_string(&csv)?)?;
    let operators = data::read_operators(&std::fs::read_to_string(&ops)?)?;
    let meta: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&meta)?)?;
    let downloaded = meta["stazeno"].as_str().context("vozovy-park.meta.json: chybí \"stazeno\"")?;
    let file = data::to_fleet_file(&rows, &operators, downloaded);
    let json = serde_json::to_string(&file)?;
    let out = dist.join(DIST_FILE);
    std::fs::create_dir_all(out.parent().expect("soubor má složku"))?;
    std::fs::write(&out, &json)?;
    println!("vozový park ({downloaded}): {} vozů, {:.0} kB", file.vehicles.len(), json.len() as f64 / 1024.0);
    Ok(())
}

/// Pauza mezi načtením dvou stránek webu (podmínka provozovatele: nezatížit server; nesnižovat pod 20 s).
pub const PAGE_DELAY: std::time::Duration = std::time::Duration::from_secs(30);
/// Jak dlouho platí stažená stránka v cache.
pub const CACHE_MAX_AGE: std::time::Duration = std::time::Duration::from_secs(7 * 86_400);
/// Jak dlouho čekat, než Safari dokončí ochrannou stránku Websupport.
pub const CHALLENGE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);
const CACHE_DIR: &str = ".vozovy-park-cache";
/// Nejvíc stránek na dopravce (DPP má ~30); víc = chyba webu, ne důvod stahovat dál.
pub const MAX_PAGES: u32 = 60;

pub fn check_page_limit(page: u32) -> Result<()> {
    if page > MAX_PAGES {
        anyhow::bail!("víc než {MAX_PAGES} stránek u jednoho dopravce – stahování zastaveno");
    }
    Ok(())
}

/// Ctrl+C: stahování skončí chybou, takže `Drop` u Safari ukončí session i safaridriver.
static INTERRUPTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn check_interrupted(stop: &std::sync::atomic::AtomicBool) -> Result<()> {
    if stop.load(std::sync::atomic::Ordering::Relaxed) {
        anyhow::bail!("přerušeno (Ctrl+C); stažené stránky zůstávají v cache");
    }
    Ok(())
}

/// Spánek po sekundách, který skončí chybou při Ctrl+C.
pub fn sleep_interruptible(d: std::time::Duration, stop: &std::sync::atomic::AtomicBool) -> Result<()> {
    let end = std::time::Instant::now() + d;
    loop {
        check_interrupted(stop)?;
        let left = end.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            return Ok(());
        }
        std::thread::sleep(left.min(std::time::Duration::from_secs(1)));
    }
}

/// „Stav k“ (`YYYY-MM-DD`, čas PID): datum nejstarší stránky použité z cache, jinak dnešek.
pub fn downloaded_date(oldest_page: Option<std::time::SystemTime>, now: std::time::SystemTime) -> String {
    let t: chrono::DateTime<chrono::Utc> = oldest_page.map_or(now, |p| p.min(now)).into();
    t.with_timezone(&pid_core::time::TZ).format("%Y-%m-%d").to_string()
}

/// Zápis přes dočasný soubor vedle cíle a přejmenování: přerušený běh nenechá polovičatý soubor.
pub fn write_atomic(path: &Path, contents: &str) -> Result<()> {
    let tmp = path.with_extension(format!("{}.tmp", path.extension().and_then(|e| e.to_str()).unwrap_or("")));
    std::fs::write(&tmp, contents).with_context(|| format!("zápis {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("přejmenování na {}", path.display()))
}

pub fn cache_is_fresh(modified: std::time::SystemTime, now: std::time::SystemTime) -> bool {
    now.duration_since(modified).map_or(true, |age| age <= CACHE_MAX_AGE)
}

fn page_url(site_id: u32, page: u32) -> String {
    format!("https://seznam-autobusu.cz/seznam?prov=1&iddopravce={site_id}&page={page}")
}

/// Stahuje pomalu přes Safari; `None` = Safari zatím nespuštěné (vše z cache).
struct Downloader {
    safari: Option<crate::webdriver::Safari>,
    last: Option<std::time::Instant>,
}

impl Downloader {
    fn fetch(&mut self, url: &str) -> Result<String> {
        if let Some(last) = self.last {
            sleep_interruptible(PAGE_DELAY.saturating_sub(last.elapsed()), &INTERRUPTED)?;
        }
        if self.safari.is_none() {
            self.safari = Some(crate::webdriver::Safari::start("vozovy-park")?);
        }
        let safari = self.safari.as_ref().expect("právě spuštěno");
        check_interrupted(&INTERRUPTED)?;
        safari.get(url)?;
        self.last = Some(std::time::Instant::now());
        let deadline = std::time::Instant::now() + CHALLENGE_TIMEOUT;
        loop {
            let html = safari.source()?;
            if !parse::is_challenge(&html) {
                return Ok(html);
            }
            if std::time::Instant::now() > deadline {
                anyhow::bail!("ochranná stránka webu se nedokončila do {} s: {url}", CHALLENGE_TIMEOUT.as_secs());
            }
            sleep_interruptible(std::time::Duration::from_secs(2), &INTERRUPTED)?;
        }
    }
}

/// `cargo xtask vozovy-park`: stáhne přehledy vozů dopravců z převodní tabulky a zapíše CSV.
pub fn run(root: &Path, fresh: bool) -> Result<()> {
    let mut operators = data::read_operators(&std::fs::read_to_string(root.join(OPERATORS_CSV))?)?;
    // Ladění: PIDT_FLEET_ONLY=1102 stáhne jen jednoho dopravce a CSV nezapíše.
    let only: Option<u32> = std::env::var("PIDT_FLEET_ONLY").ok().and_then(|v| v.parse().ok());
    if let Some(id) = only {
        operators.retain(|o| o.site_id == id);
    }
    let cache = root.join(CACHE_DIR);
    std::fs::create_dir_all(&cache)?;
    ctrlc::set_handler(|| INTERRUPTED.store(true, std::sync::atomic::Ordering::Relaxed))
        .context("nastavení obsluhy Ctrl+C")?;
    let mut dl = Downloader { safari: None, last: None };
    let mut pages = Vec::new();
    // Nejstarší stránka použitá z cache určuje „stav k“.
    let mut oldest_page: Option<std::time::SystemTime> = None;
    for op in &operators {
        let mut op_pages = Vec::new();
        for n in 1.. {
            check_page_limit(n)?;
            let file = cache.join(format!("{}-{n}.html", op.site_id));
            let modified = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
            let cached = !fresh && modified.is_some_and(|m| cache_is_fresh(m, std::time::SystemTime::now()));
            let html = if cached {
                oldest_page = match (oldest_page, modified) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                };
                std::fs::read_to_string(&file)?
            } else {
                println!("stahuji {} – strana {n}", op.gtfs_name);
                let html = dl.fetch(&page_url(op.site_id, n))?;
                // Do cache jen skutečný přehled vozů; jiná stránka (chyba, ochrana) je chyba běhu.
                if !parse::is_fleet_page(&parse::parse_page(&html, n)) {
                    anyhow::bail!("stránka není přehled vozů: {}", page_url(op.site_id, n));
                }
                std::fs::write(&file, &html)?;
                html
            };
            let page = parse::parse_page(&html, n);
            if !parse::is_fleet_page(&page) {
                anyhow::bail!("stránka v cache není přehled vozů, smaž {}", file.display());
            }
            let has_next = page.has_next;
            op_pages.push(page);
            if !has_next {
                break;
            }
        }
        pages.push((op.clone(), op_pages));
    }
    drop(dl);

    let rows = data::build_rows(&pages);
    println!("\nvozy podle dopravců:");
    for op in &operators {
        let n = rows.iter().filter(|r| r.operator == op.gtfs_name).count();
        println!("  {n:>5}  {}{}", op.gtfs_name, if n == 0 { "  ⚠ žádné vozy" } else { "" });
    }
    report_missing_operators(root, &operators);
    if only.is_some() {
        println!("\nPIDT_FLEET_ONLY: CSV se nezapisuje ({} vozů).", rows.len());
        return Ok(());
    }
    let csv_path = root.join(FLEET_CSV);
    let previous = std::fs::read_to_string(&csv_path).ok();
    data::check_not_worse(&rows, previous.as_deref())?;
    write_atomic(&csv_path, &data::write_csv(&rows))?;
    let date = downloaded_date(oldest_page, std::time::SystemTime::now());
    write_atomic(&root.join(FLEET_META), &format!("{{\n  \"stazeno\": \"{date}\"\n}}\n"))?;
    println!("\nzapsáno {} ({} vozů, stav k {date})", FLEET_CSV, rows.len());
    let ambiguous = pid_core::fleet::Fleet::new(data::to_fleet_file(&rows, &operators, &date)).ambiguous();
    if !ambiguous.is_empty() {
        println!("\nnejednoznačná čísla (aplikace nepředvolí vůz, #48):");
        for (op, number) in &ambiguous {
            println!("  {number:>8}  {op}");
        }
    }
    Ok(())
}

/// Dopravci z aktuálního GTFS v `.gtfs/`, kteří v převodní tabulce chybí (jen výpis).
fn report_missing_operators(root: &Path, operators: &[data::OperatorRow]) {
    let Ok(text) = std::fs::read_to_string(root.join(".gtfs/route_sub_agencies.txt")) else { return };
    let mut rdr = csv::Reader::from_reader(text.trim_start_matches('\u{feff}').as_bytes());
    let Ok(headers) = rdr.headers().cloned() else { return };
    let Some(col) = headers.iter().position(|h| h == "sub_agency_name") else { return };
    let mut missing: Vec<String> = rdr
        .records()
        .filter_map(|r| r.ok()?.get(col).map(str::to_string))
        .filter(|n| !operators.iter().any(|o| &o.gtfs_name == n))
        .collect();
    missing.sort();
    missing.dedup();
    if !missing.is_empty() {
        println!("\ndopravci z GTFS bez řádku v {OPERATORS_CSV} (vlaky a přívoz jsou vynechané záměrně):");
        for n in missing {
            println!("  {n}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundle_writes_json_and_skips_missing() {
        let root = std::env::temp_dir().join(format!("pidt-fleet-{}", std::process::id()));
        let dist = root.join("dist");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("data")).unwrap();
        bundle(&root, &dist).unwrap();
        assert!(!dist.join(DIST_FILE).exists());

        std::fs::write(root.join(OPERATORS_CSV), "gtfs_nazev,iddopravce\n\"Dopravní podnik hl. m. Prahy, akciová společnost\",106\n").unwrap();
        std::fs::write(root.join(FLEET_CSV), "dopravce,cislo,typ,rok,spz\n\"Dopravní podnik hl. m. Prahy, akciová společnost\",9301,Škoda 15T3,2014,\n").unwrap();
        std::fs::write(root.join(FLEET_META), r#"{"stazeno": "2026-12-10"}"#).unwrap();
        bundle(&root, &dist).unwrap();
        let f: pid_core::fleet::FleetFile =
            serde_json::from_str(&std::fs::read_to_string(dist.join(DIST_FILE)).unwrap()).unwrap();
        assert_eq!(f.downloaded, "2026-12-10");
        assert_eq!(f.vehicles[0].number, "9301");
        assert_eq!(f.vehicles[0].year, Some(2014));
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    #[test]
    fn cache_is_fresh_for_seven_days() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        let day = Duration::from_secs(86_400);
        assert!(cache_is_fresh(now - day * 6, now));
        assert!(!cache_is_fresh(now - day * 8, now));
        assert!(cache_is_fresh(now + day, now)); // hodiny v budoucnu = čerstvé
    }

    #[test]
    fn page_limit() {
        assert!(check_page_limit(MAX_PAGES).is_ok());
        assert!(check_page_limit(MAX_PAGES + 1).is_err());
    }
}

#[cfg(test)]
mod interrupt_tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    #[test]
    fn sleep_stops_when_interrupted() {
        let stop = AtomicBool::new(true);
        let t = Instant::now();
        assert!(sleep_interruptible(Duration::from_secs(30), &stop).is_err());
        assert!(t.elapsed() < Duration::from_secs(2));
        assert!(sleep_interruptible(Duration::from_millis(10), &AtomicBool::new(false)).is_ok());
    }

    #[test]
    fn downloaded_date_is_oldest_cached_page() {
        use std::time::{Duration, SystemTime};
        // 2026-12-11 08:00 UTC a 2026-12-10 13:21 UTC
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_796_976_000);
        let page = SystemTime::UNIX_EPOCH + Duration::from_secs(1_796_908_860);
        assert_eq!(downloaded_date(Some(page), now), "2026-12-10");
        assert_eq!(downloaded_date(None, now), "2026-12-11");
    }

    #[test]
    fn write_atomic_replaces_file_and_leaves_no_temp() {
        let dir = std::env::temp_dir().join(format!("pidt-atomic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("vozovy-park.csv");
        write_atomic(&f, "první").unwrap();
        write_atomic(&f, "druhý").unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "druhý");
        let names: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(names, ["vozovy-park.csv"]);
    }
}
