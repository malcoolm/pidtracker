//! Build úlohy: `cargo xtask dist`.

mod e2e;
mod fleet;
mod perf;
mod preview;
mod webdriver;

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use clap::{Parser, Subcommand};

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Sestaví distribuční složku `dist/` pro GitHub Pages.
    Dist {
        /// Cesta, pod kterou aplikace poběží (CI předává GitHub Pages podcestu `/pidtracker/`).
        #[arg(long, default_value = "/")]
        public_url: String,
        /// Lokální GTFS (zip nebo rozbalená složka).
        #[arg(long, conflicts_with_all = ["fetch_gtfs", "no_data"])]
        gtfs: Option<PathBuf>,
        /// Stáhnout aktuální PID GTFS.
        #[arg(long, conflicts_with = "no_data")]
        fetch_gtfs: bool,
        /// Sestavit bez dat jízdního řádu.
        #[arg(long)]
        no_data: bool,
    },
    /// Stáhne vozový park dopravců PID ze seznam-autobusu.cz přes Safari (jen macOS, ~1 h)
    /// do data/vozovy-park.csv.
    VozovyPark {
        /// Ignorovat stažené stránky v cache a stáhnout vše znovu.
        #[arg(long)]
        fresh: bool,
    },
    /// Vývojový server (trunk) na http://localhost:8080 s automatickým obnovením stránky;
    /// bez dat jízdního řádu a vozového parku (ty přidává `preview`).
    Serve,
    /// Sestaví aplikaci s daty (jako `dist`) a spustí lokální server na http://127.0.0.1:8090.
    Preview {
        /// Lokální GTFS (zip nebo rozbalená složka).
        #[arg(long, conflicts_with_all = ["fetch_gtfs", "no_data"])]
        gtfs: Option<PathBuf>,
        /// Stáhnout aktuální PID GTFS.
        #[arg(long, conflicts_with = "no_data")]
        fetch_gtfs: bool,
        /// Bez dat jízdního řádu.
        #[arg(long)]
        no_data: bool,
    },
    /// Automatické testy ve skutečném Safari nad připravenými daty (jen macOS, #50).
    /// Bez přepínače bez jízdního řádu (testy kilometrů se přeskočí).
    E2e {
        /// Lokální GTFS (zip nebo rozbalená složka).
        #[arg(long, conflicts_with_all = ["fetch_gtfs", "no_data"])]
        gtfs: Option<PathBuf>,
        /// Stáhnout aktuální PID GTFS.
        #[arg(long, conflicts_with = "no_data")]
        fetch_gtfs: bool,
        /// Bez dat jízdního řádu (výchozí).
        #[arg(long)]
        no_data: bool,
    },
    /// Změří rychlost hlavních operací v Safari a porovná s minulým buildem (jen macOS, #51).
    Perf {
        /// Lokální GTFS (zip nebo rozbalená složka).
        #[arg(long, conflicts_with = "fetch_gtfs")]
        gtfs: Option<PathBuf>,
        /// Stáhnout aktuální PID GTFS.
        #[arg(long)]
        fetch_gtfs: bool,
    },
    /// Všechny kontroly před commitem (#31): clippy (workspace i wasm32 `app`),
    /// `cargo deny check` a testy. Stejné kontroly běží v CI.
    Check,
}

fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::Dist { public_url, gtfs, fetch_gtfs, no_data } => dist(&public_url, data_source(gtfs, fetch_gtfs, no_data)?, true),
        Cmd::Serve => serve(),
        Cmd::Preview { gtfs, fetch_gtfs, no_data } => {
            dist("/", data_source(gtfs, fetch_gtfs, no_data)?, true)?;
            let listener = std::net::TcpListener::bind(preview::PREVIEW_ADDR)
                .with_context(|| format!("port {} je obsazený", preview::PREVIEW_ADDR))?;
            println!("\nnáhled: http://{}/  (ukončení Ctrl+C)", preview::PREVIEW_ADDR);
            preview::serve(&root().join("dist"), listener)
        }
        Cmd::E2e { gtfs, fetch_gtfs, no_data } => {
            let data = if gtfs.is_none() && !fetch_gtfs { DataSource::None } else { data_source(gtfs, fetch_gtfs, no_data)? };
            let has_timetable = !matches!(data, DataSource::None);
            // Bez Google Client ID: testy nesmí spustit přihlášení Googlem (#50).
            dist("/", data, false)?;
            let root = root();
            e2e::run(&root, &root.join("dist"), has_timetable)
        }
        Cmd::Perf { gtfs, fetch_gtfs } => {
            // Před sestavením (a stahováním GTFS): jinde než na macOS by to bylo zbytečné.
            if !cfg!(target_os = "macos") {
                bail!("perf běží jen na macOS (Safari)");
            }
            let data = match (gtfs, fetch_gtfs) {
                (Some(p), _) => DataSource::Local(p),
                (None, true) => DataSource::Fetch,
                (None, false) => bail!("perf potřebuje jízdní řád: --fetch-gtfs nebo --gtfs <cesta>"),
            };
            // Bez Google Client ID, stejně jako e2e (#50).
            dist("/", data, false)?;
            let root = root();
            let version: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(root.join("dist/version.json"))?)?;
            let build = version["build_id"].as_str().unwrap_or("?").to_string();
            perf::run(&root, &root.join("dist"), &build)
        }
        Cmd::VozovyPark { fresh } => fleet::run(&root(), fresh),
        Cmd::Check => check(),
    }
}

/// Argumenty `cargo` pro kontroly v pořadí, v jakém běží; stejné jako job `checks` v CI
/// (včetně `--locked`: neaktuální Cargo.lock je chyba, ne tichá změna).
fn check_steps() -> Vec<Vec<&'static str>> {
    vec![
        vec!["clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"],
        vec!["clippy", "-p", "app", "--target", "wasm32-unknown-unknown", "--locked", "--", "-D", "warnings"],
        vec!["deny", "check"],
        vec!["test", "--workspace", "--exclude", "app", "--locked"],
    ]
}

fn check() -> Result<()> {
    for args in check_steps() {
        let cmd = format!("cargo {}", args.join(" "));
        println!("▶ {cmd}");
        let status = Command::new("cargo").args(&args).current_dir(root()).status().with_context(|| format!("spuštění {cmd}"))?;
        if !status.success() {
            bail!("kontrola selhala: {cmd}");
        }
    }
    println!("všechny kontroly prošly");
    Ok(())
}

enum DataSource {
    None,
    Local(PathBuf),
    Fetch,
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("xtask leží v kořeni workspace").to_path_buf()
}

pub fn make_build_id(version: &str, git_hash: &str, now: DateTime<Utc>) -> String {
    format!("{version}+{git_hash}.{}", now.format("%Y%m%d%H%M"))
}

pub fn patch_sw(src: &str, build_id: &str, precache: &[String]) -> String {
    let list = serde_json::to_string(precache).expect("seznam řetězců jde vždy serializovat");
    src.replace("__BUILD_ID__", build_id).replace("__PRECACHE__", &list)
}

/// Vozový park do `dist/` a pak seznam přednačtení do sw.js – v tomto pořadí, aby v něm
/// vozový park byl (#40).
fn finish_dist(root: &Path, dist: &Path, build_id: &str) -> Result<()> {
    fleet::bundle(root, dist)?;
    let sw_path = dist.join("sw.js");
    let sw = std::fs::read_to_string(&sw_path).context("dist/sw.js chybí")?;
    let precache = precache_list(dist)?;
    std::fs::write(&sw_path, patch_sw(&sw, build_id, &precache))?;
    Ok(())
}

/// Soubory aplikace, které si service worker uloží při instalaci (bez dat, sw.js a version.json).
/// Cesty jsou relativní k umístění sw.js; "./" je samotná stránka.
pub fn precache_list(dist: &Path) -> Result<Vec<String>> {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) -> Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            if path.is_dir() {
                walk(&path, base, out)?;
            } else {
                let rel = path.strip_prefix(base)?.to_string_lossy().replace('\\', "/");
                let hidden = rel.split('/').any(|part| part.starts_with('.'));
                // Vozový park patří k sestavení (cache aplikace se s novou verzí maže, #40); jízdní řády ne.
                let data = rel.starts_with("data/") && rel != crate::fleet::DIST_FILE;
                if !hidden && rel != "sw.js" && rel != "version.json" && !data {
                    out.push(rel);
                }
            }
        }
        Ok(())
    }
    let mut out = vec!["./".to_string()];
    walk(dist, dist, &mut out)?;
    out[1..].sort();
    Ok(out)
}

fn git_hash() -> String {
    let out = |args: &[&str]| {
        Command::new("git")
            .args(args)
            .current_dir(root())
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    let hash = out(&["rev-parse", "--short=7", "HEAD"]).unwrap_or_else(|| "nogit".into());
    let dirty = out(&["status", "--porcelain"]).is_some_and(|s| !s.is_empty());
    if dirty { format!("{hash}-dirty") } else { hash }
}

/// Sezónní sady ikon (relativně ke kořeni repa), které v daný den nahradí `dist/icons`.
const HALLOWEEN_ICONS: &str = "crates/app/public/icons-halloween";
/// Zdroj je `crates/app/icons-src/vanoce.svg`.
const VANOCE_ICONS: &str = "crates/app/public/icons-vanoce";

fn seasonal_icons(date: chrono::NaiveDate) -> Option<&'static str> {
    use pid_core::season::{Season, season};
    season(date).map(|s| match s {
        Season::Halloween => HALLOWEEN_ICONS,
        Season::Vanoce => VANOCE_ICONS,
    })
}

fn data_source(gtfs: Option<PathBuf>, fetch_gtfs: bool, no_data: bool) -> Result<DataSource> {
    Ok(match (gtfs, fetch_gtfs, no_data) {
        (Some(p), _, _) => DataSource::Local(p),
        (None, true, _) => DataSource::Fetch,
        (None, false, true) => DataSource::None,
        (None, false, false) => bail!("zadej --gtfs <cesta>, --fetch-gtfs nebo --no-data"),
    })
}

/// `trunk serve` ve `crates/app` (port z `Trunk.toml`) s Google Client ID.
fn serve() -> Result<()> {
    let root = root();
    let mut trunk = Command::new("trunk");
    trunk.arg("serve").current_dir(root.join("crates/app"));
    if let Some(id) = client_id_for(&root, true) {
        trunk.env("PIDTRACKER_GOOGLE_CLIENT_ID", id);
    }
    let status = trunk.status().context("spuštění trunk (nainstaluj: cargo install trunk --locked)")?;
    if !status.success() {
        bail!("trunk serve skončil chybou");
    }
    Ok(())
}

/// Neverzovaný soubor s Google Client ID v kořeni repa (alternativa k proměnné prostředí).
const CLIENT_ID_FILE: &str = ".google-client-id";

/// Google Client ID: neprázdná proměnná `PIDTRACKER_GOOGLE_CLIENT_ID`, jinak první neprázdný řádek
/// souboru [`CLIENT_ID_FILE`] (řádky s `#` jsou komentáře).
fn google_client_id(env: Option<String>, file: Option<String>) -> Option<String> {
    env.map(|e| e.trim().to_string()).filter(|e| !e.is_empty()).or_else(|| {
        file?.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_string)
    })
}

/// Client ID pro sestavení: bez přihlášení (testy v prohlížeči) nikdy, jinak proměnná, pak soubor.
fn build_client_id(with_login: bool, env: Option<String>, file: Option<String>) -> Option<String> {
    with_login.then(|| google_client_id(env, file)).flatten()
}

/// Text souboru v UTF-8 (i s BOM) nebo UTF-16 s BOM (PowerShell `>`); BOM se odstraní.
fn decode_text(bytes: &[u8]) -> Option<String> {
    match bytes {
        [0xFF, 0xFE, rest @ ..] => String::from_utf16(&rest.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()).ok(),
        [0xFE, 0xFF, rest @ ..] => String::from_utf16(&rest.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect::<Vec<_>>()).ok(),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8(rest.to_vec()).ok(),
        _ => String::from_utf8(bytes.to_vec()).ok(),
    }
}

/// Client ID pro sestavení aplikace; bez něj upozorní, že přihlášení Googlem nepůjde.
fn client_id_for(root: &Path, with_login: bool) -> Option<String> {
    if !with_login {
        return None;
    }
    let id = build_client_id(
        with_login,
        std::env::var("PIDTRACKER_GOOGLE_CLIENT_ID").ok(),
        std::fs::read(root.join(CLIENT_ID_FILE)).ok().and_then(|b| {
            let text = decode_text(&b);
            if text.is_none() {
                println!("upozornění: {CLIENT_ID_FILE} nejde přečíst jako text (UTF-8 nebo UTF-16)");
            }
            text
        }),
    );
    if id.is_none() {
        println!("upozornění: chybí Google Client ID (PIDTRACKER_GOOGLE_CLIENT_ID nebo {CLIENT_ID_FILE}) – přihlášení Googlem nebude fungovat");
    }
    id
}

/// Sestaví `dist/`; `with_login` = s Google Client ID (bez něj aplikace přihlášení nezkouší).
fn dist(public_url: &str, data: DataSource, with_login: bool) -> Result<()> {
    let root = root();
    let dist = root.join("dist");
    let now = Utc::now();
    let version = env!("CARGO_PKG_VERSION");
    let build_id = make_build_id(version, &git_hash(), now);
    let built_at = now.format("%Y-%m-%dT%H:%M:%SZ").to_string();

    let mut trunk = Command::new("trunk");
    trunk
        .args(["build", "--release", "--public-url", public_url])
        .current_dir(root.join("crates/app"))
        .env("PIDTRACKER_BUILD_ID", &build_id)
        .env("PIDTRACKER_BUILT_AT", &built_at);
    match client_id_for(&root, with_login) {
        Some(id) => trunk.env("PIDTRACKER_GOOGLE_CLIENT_ID", id),
        None => trunk.env_remove("PIDTRACKER_GOOGLE_CLIENT_ID"),
    };
    let status = trunk
        .status()
        .context("spuštění trunk (nainstaluj: cargo install trunk --locked)")?;
    if !status.success() {
        bail!("trunk build selhal");
    }

    // Ikona na ploše iPhonu se bere při přidání na plochu, proto se sezónní sada nasazuje buildem.
    if let Some(dir) = seasonal_icons(now.with_timezone(&pid_core::time::TZ).date_naive()) {
        for entry in std::fs::read_dir(root.join(dir))? {
            let entry = entry?;
            std::fs::copy(entry.path(), dist.join("icons").join(entry.file_name()))?;
        }
        println!("sezónní ikony: {dir}");
    }

    let version_json = serde_json::json!({
        "app_version": version,
        "build_id": build_id,
        "built_at": built_at,
    });
    std::fs::write(dist.join("version.json"), serde_json::to_string_pretty(&version_json)?)?;

    let source = match data {
        DataSource::None => None,
        DataSource::Local(p) => Some(gtfs_prep::FeedSource::Path(p)),
        DataSource::Fetch => Some(gtfs_prep::FeedSource::Fetch),
    };
    if let Some(source) = source {
        let feed = gtfs_prep::prepare_feed(source, &root.join(".gtfs"))?;
        let timetable = gtfs_prep::build_timetable(&feed, now)?;
        let info = gtfs_prep::write_output(&timetable, &dist.join("data"))?;
        println!(
            "jízdní řád {} ({}–{}): {:.2} MB",
            info.version,
            timetable.feed_start,
            timetable.feed_end,
            info.bytes as f64 / 1024.0 / 1024.0
        );
    }

    finish_dist(&root, &dist, &build_id)?;

    println!("dist hotov: {} ({build_id})", dist.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_runs_clippy_both_targets_deny_and_tests() {
        let steps: Vec<String> = check_steps().iter().map(|s| s.join(" ")).collect();
        assert!(steps[0].starts_with("clippy --workspace --all-targets --locked") && steps[0].ends_with("-D warnings"));
        assert!(steps[1].contains("-p app --target wasm32-unknown-unknown --locked") && steps[1].ends_with("-D warnings"));
        assert_eq!(steps[2], "deny check");
        assert!(steps[3].starts_with("test --workspace --exclude app --locked"));
        assert_eq!(steps.len(), 4);
    }
    use chrono::TimeZone;

    #[test]
    fn halloween_icons_only_in_season() {
        let d = |m, dd| chrono::NaiveDate::from_ymd_opt(2027, m, dd).unwrap();
        assert_eq!(seasonal_icons(d(10, 23)), None);
        assert_eq!(seasonal_icons(d(10, 24)), Some(HALLOWEEN_ICONS));
        assert_eq!(seasonal_icons(d(11, 4)), Some(HALLOWEEN_ICONS));
        assert_eq!(seasonal_icons(d(11, 5)), None);
    }

    #[test]
    fn christmas_icons_only_in_season() {
        let d = |y, m, dd| chrono::NaiveDate::from_ymd_opt(y, m, dd).unwrap();
        assert_eq!(seasonal_icons(d(2026, 11, 27)), None);
        assert_eq!(seasonal_icons(d(2026, 11, 28)), Some(VANOCE_ICONS));
        assert_eq!(seasonal_icons(d(2026, 12, 28)), Some(VANOCE_ICONS));
        assert_eq!(seasonal_icons(d(2026, 12, 29)), None);
        assert_eq!(seasonal_icons(d(2028, 12, 1)), None);
        assert_eq!(seasonal_icons(d(2028, 12, 2)), Some(VANOCE_ICONS));
    }

    #[test]
    fn seasonal_icon_sets_complete() {
        let root = root();
        for dir in [HALLOWEEN_ICONS, VANOCE_ICONS] {
            for f in ["apple-touch-icon.png", "icon-192.png", "icon-512.png"] {
                assert!(root.join(dir).join(f).is_file(), "{dir}/{f}");
            }
        }
    }

    #[test]
    fn build_id_format() {
        let id = make_build_id(
            "0.1.0",
            "a1b2c3d",
            chrono::Utc.with_ymd_and_hms(2026, 10, 25, 12, 0, 0).unwrap(),
        );
        assert_eq!(id, "0.1.0+a1b2c3d.202610251200");
    }

    #[test]
    fn sw_placeholder_replaced() {
        assert_eq!(
            patch_sw("const V='__BUILD_ID__'; const P=__PRECACHE__;", "X", &["./".into(), "a.js".into()]),
            r#"const V='X'; const P=["./","a.js"];"#
        );
    }

    #[test]
    fn precache_list_covers_app_shell_only() {
        let dir = std::env::temp_dir().join(format!("pt-precache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for f in [
            "index.html",
            "app-1.js",
            "app-1_bg.wasm",
            "style-2.css",
            "manifest.webmanifest",
            "icons/icon-192.png",
            "snippets/app-3/inline0.js",
            "sw.js",
            "version.json",
            "data/manifest.json",
            "data/timetable-x.pidt",
            "data/vozovy-park.json",
            ".trunk-lock",
        ] {
            let p = dir.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        let list = precache_list(&dir).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(
            list,
            vec![
                "./",
                "app-1.js",
                "app-1_bg.wasm",
                "data/vozovy-park.json",
                "icons/icon-192.png",
                "index.html",
                "manifest.webmanifest",
                "snippets/app-3/inline0.js",
                "style-2.css",
            ]
        );
    }

    #[test]
    fn service_worker_precaches_bundled_fleet() {
        let root = std::env::temp_dir().join(format!("pt-finish-{}", std::process::id()));
        let dist = root.join("dist");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("data")).unwrap();
        std::fs::create_dir_all(&dist).unwrap();
        std::fs::write(dist.join("index.html"), "x").unwrap();
        std::fs::write(dist.join("sw.js"), "const PRECACHE = __PRECACHE__;").unwrap();
        std::fs::write(root.join(fleet::OPERATORS_CSV), "gtfs_nazev,iddopravce\nDP,106\n").unwrap();
        std::fs::write(root.join(fleet::FLEET_CSV), "dopravce,cislo,typ,rok,spz\nDP,9301,Škoda 15T3,2014,\n").unwrap();
        std::fs::write(root.join(fleet::FLEET_META), r#"{"stazeno": "2026-12-10"}"#).unwrap();
        finish_dist(&root, &dist, "B").unwrap();
        let sw = std::fs::read_to_string(dist.join("sw.js")).unwrap();
        let _ = std::fs::remove_dir_all(&root);
        assert!(sw.contains("data/vozovy-park.json"), "{sw}");
    }

    #[test]
    fn client_id_from_env_then_file() {
        assert_eq!(google_client_id(Some("env.apps".into()), Some("file.apps\n".into())).as_deref(), Some("env.apps"));
        assert_eq!(google_client_id(Some("  ".into()), Some("file.apps\n# komentář".into())).as_deref(), Some("file.apps"));
        assert_eq!(google_client_id(None, Some("\n".into())), None);
        assert_eq!(google_client_id(None, None), None);
    }

    #[test]
    fn client_id_file_in_utf16_or_with_bom() {
        // PowerShell 5.1 `>` zapisuje UTF-16LE s BOM, PowerShell 7 může přidat UTF-8 BOM.
        let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain("id.apps\r\n".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(decode_text(&utf16).as_deref(), Some("id.apps\r\n"));
        let bom = [&[0xEF, 0xBB, 0xBF][..], b"id.apps\n"].concat();
        assert_eq!(google_client_id(None, decode_text(&bom)).as_deref(), Some("id.apps"));
        assert_eq!(decode_text(b"id.apps").as_deref(), Some("id.apps"));
    }

    #[test]
    fn e2e_build_has_no_google_client_id() {
        // Testy v prohlížeči nesmí spustit přihlášení Googlem, i když je Client ID nastavené (#50).
        assert_eq!(build_client_id(false, Some("env-id".into()), Some("file-id".into())), None);
        assert_eq!(build_client_id(true, Some("env-id".into()), None).as_deref(), Some("env-id"));
    }
}
