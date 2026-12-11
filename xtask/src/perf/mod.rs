//! Hlídání rychlosti aplikace mezi sestaveními (`cargo xtask perf`, #51).
//!
//! Aplikace se sestaví s jízdním řádem, Safari projde měřené operace 1× na zahřátí a 5× naostro;
//! mediány se připíšou do `perf/vysledky.csv` a porovnají s minulým měřením ze stejného Macu.

pub mod results;

use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, bail};

use crate::e2e::{Ctx, seed};
use crate::webdriver::Safari;
use results::{OPS, Row};

const ROUNDS: usize = 5;
const RIDES: usize = 500;

/// Model Macu (`hw.model`, např. „Mac18,1“); jméno počítače se nepoužívá (repo je veřejné).
fn machine_model() -> String {
    std::process::Command::new("sysctl")
        .args(["-n", "hw.model"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "neznámý-mac".into())
}

/// Čas (ms) od klepnutí na položku menu do splnění podmínky (kontrola každých 5 ms přes
/// `setTimeout`: `requestAnimationFrame` se v okně na pozadí zastaví); `step` = JS volaný při každé kontrole
/// (např. klepnutí na „Vše“), `done_cond` = podmínka konce.
fn timed_menu(ctx: &Ctx, item: &str, step: &str, done_cond: &str) -> Result<f64> {
    ctx.safari.exec("document.querySelector('.topbar-btn[aria-label=\"Menu\"]').click();")?;
    ctx.wait("document.querySelector('nav.menu')")?;
    let item = serde_json::to_string(item)?;
    let v = ctx.safari.exec_async(&format!(
        "const t0 = performance.now();
         [...document.querySelectorAll('nav.menu button')].find(b => b.textContent.trim().startsWith({item})).click();
         const end = t0 + 20000;
         const tick = () => {{
           try {{ {step} }} catch (e) {{}}
           if ({done_cond}) return done(performance.now() - t0);
           if (performance.now() > end) return done(null);
           setTimeout(tick, 5);
         }};
         setTimeout(tick, 0);"
    ))?;
    v.as_f64().with_context(|| format!("{item}: nedočkal jsem se do 20 s"))
}

/// Vyplní vyhledávací pole se zástupným textem `placeholder` a klepne na čip zastávky `stop`.
/// `clear` = měření, které se vymaže těsně před klepnutím (ve stejném skriptu), aby první záznam
/// patřil právě této zastávce, ne např. nejbližší zastávce vybrané podle polohy.
fn pick_stop(ctx: &Ctx, placeholder: &str, stop: &str, clear: Option<&str>) -> Result<()> {
    let (p, s) = (serde_json::to_string(placeholder)?, serde_json::to_string(stop)?);
    ctx.wait(&format!("document.querySelector('input[placeholder=' + JSON.stringify({p}) + ']')"))?;
    ctx.safari.exec(&format!(
        "const i = document.querySelector('input[placeholder=' + JSON.stringify({p}) + ']');
         i.value = {s}; i.dispatchEvent(new Event('input', {{ bubbles: true }}));"
    ))?;
    let chip = format!(
        "[...document.querySelector('input[placeholder=' + JSON.stringify({p}) + ']').closest('.picker').querySelectorAll('.chip')]
           .find(c => c.firstChild && c.firstChild.textContent.trim() === {s})"
    );
    ctx.wait(&chip)?;
    let clear = match clear {
        Some(name) => format!("performance.clearMeasures({});", serde_json::to_string(name)?),
        None => String::new(),
    };
    ctx.safari.exec(&format!("{clear} {chip}.click();"))?;
    Ok(())
}

/// Délka měření `name` (performance.measure) po posledním vymazání; aplikace drží jen poslední.
fn first_measure(ctx: &Ctx, name: &str) -> Result<f64> {
    let n = serde_json::to_string(name)?;
    ctx.wait(&format!("performance.getEntriesByName({n}, 'measure').length > 0"))?;
    ctx.safari.exec(&format!("return performance.getEntriesByName({n}, 'measure')[0].duration"))?
        .as_f64()
        .with_context(|| format!("měření {name} chybí"))
}

/// Jedno kolo měření všech operací (pořadí sloupců `OPS`).
fn round(ctx: &Ctx) -> Result<[f64; 6]> {
    // Spuštění a jízdní řád: obnovená stránka s 500 jízdami v úložišti.
    ctx.open("")?;
    ctx.wait("performance.getEntriesByName('pt:ready').length > 0")?;
    let spusteni = ctx.safari.exec("return performance.getEntriesByName('pt:ready')[0].startTime")?.as_f64().context("pt:ready")?;
    let jizdni_rad = ctx.safari.exec("return performance.getEntriesByName('pt:jizdni-rad', 'measure').at(-1).duration")?.as_f64().context("pt:jizdni-rad")?;

    let historie = timed_menu(
        ctx,
        "Historie",
        "const v = [...document.querySelectorAll('.history .segmented button')].find(b => b.textContent.trim() === 'Vše'); if (v && !v.classList.contains('selected')) v.click();",
        &format!("document.querySelectorAll('.ride-row').length === {RIDES}"),
    )?;
    let statistiky = timed_menu(
        ctx,
        "Statistiky",
        "const c = [...document.querySelectorAll('.stats .segmented button')].find(b => b.textContent.trim() === 'Celkem'); if (c && !c.classList.contains('selected')) c.click();",
        &format!(
            "[...document.querySelectorAll('.stats-grid .card .kpis')].some(k => k.querySelector('strong').textContent === '{RIDES}' && k.querySelectorAll('strong')[2].textContent !== '0 km')"
        ),
    )?;

    // Odjezdy: nová jízda → zastávka Malovanka.
    ctx.open("")?;
    ctx.click_text("＋ Nová jízda")?;
    pick_stop(ctx, "Hledat zastávku nebo napsat název…", "Malovanka", Some("pt:odjezdy"))?;
    ctx.wait("document.querySelector('.dep-row')")?;
    let odjezdy = first_measure(ctx, "pt:odjezdy")?;
    // Pojistka: měřila se opravdu Malovanka, ne zastávka vybraná podle polohy.
    // (Po výběru čip zmizí mezi návrhy okolí; název zůstane v poli.)
    let vybrana = ctx.safari.exec("const i = document.querySelector('input[placeholder=\"Hledat zastávku nebo napsat název…\"]'); return i && i.value")?;
    if vybrana.as_str() != Some("Malovanka") {
        bail!("odjezdy: vybraná zastávka je {vybrana}, čekáno Malovanka");
    }

    // Spojení Malovanka → Národní třída, odjezd teď.
    ctx.open("")?;
    ctx.menu("Spojení")?;
    // S polohou je místo pole „Odkud“ tlačítko „📍 Moje poloha“ → „Jiná zastávka…“. Čeká se, až
    // se poloha dozjišťuje: když selže, aplikace sama přepne na pole Odkud.
    ctx.wait("document.querySelector('input[placeholder=\"Odkud – zastávka…\"]') || (document.querySelector('.search-from') && !document.querySelector('.search-from').textContent.includes('zjišťuji'))")?;
    if ctx.safari.exec("return !document.querySelector('input[placeholder=\"Odkud – zastávka…\"]')")?.as_bool() == Some(true) {
        ctx.safari.exec("document.querySelector('.search-from').click();")?;
        ctx.click_text("Jiná zastávka…")?;
    }
    pick_stop(ctx, "Odkud – zastávka…", "Malovanka", None)?;
    pick_stop(ctx, "Kam – zastávka…", "Národní třída", None)?;
    ctx.safari.exec("performance.clearMeasures('pt:spojeni');")?;
    ctx.click_text("Hledat")?;
    ctx.safari.wait_until("document.querySelector('.journey-card')", Duration::from_secs(30))?;
    let spojeni = first_measure(ctx, "pt:spojeni")?;

    Ok([spusteni, jizdni_rad, spojeni, odjezdy, historie, statistiky])
}

/// Změří operace nad sestavenou složkou `dist` (s jízdním řádem) a připíše výsledek.
pub fn run(root: &Path, dist: &Path, build_id: &str) -> Result<()> {
    if !cfg!(target_os = "macos") {
        bail!("perf běží jen na macOS (Safari)");
    }
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dist.join("data/manifest.json")).context("dist bez jízdního řádu")?)?;
    let jizdni_rad = results::timetable_id(&manifest);

    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    let base = format!("http://{}/", listener.local_addr()?);
    let served = dist.to_path_buf();
    std::thread::spawn(move || crate::preview::serve(&served, listener));

    ctrlc::set_handler(|| {
        crate::webdriver::kill_driver();
        eprintln!("\npřerušeno");
        std::process::exit(130);
    })
    .context("obsluha Ctrl+C")?;
    let now = chrono::Local::now().fixed_offset();
    let safari = Safari::start("perf")?;
    safari.set_window(390, 844)?;
    safari.set_script_timeout(Duration::from_secs(60))?;
    let ctx = Ctx::new(&safari, base, root.join("target/perf"), true, now);
    ctx.open_history(&seed::many_rides(now, RIDES))?;

    let mut samples: Vec<Vec<f64>> = vec![Vec::new(); OPS.len()];
    for i in 0..=ROUNDS {
        let r = round(&ctx).with_context(|| format!("kolo {i}"))?;
        if i == 0 {
            println!("zahřívací kolo hotovo");
            continue;
        }
        println!("kolo {i}/{ROUNDS}: {}", r.iter().map(|v| format!("{v:.0}")).collect::<Vec<_>>().join(" / "));
        for (s, v) in samples.iter_mut().zip(r) {
            s.push(v);
        }
    }
    drop(safari);

    let medians: [Option<f64>; 6] = std::array::from_fn(|i| Some(results::median(&mut samples[i])));
    let row: Row = results::row_from(build_id, &now.to_rfc3339(), &machine_model(), &jizdni_rad, &medians)?;
    println!("\nmediány ({ROUNDS} kol), {}:", row.pocitac);
    for (op, ms) in OPS.iter().zip(row.ms) {
        println!("  {op:<15} {ms:>6} ms");
    }
    let path = root.join("perf/vysledky.csv");
    let history = std::fs::read_to_string(&path).map(|t| results::parse_csv(&t)).unwrap_or_default();
    println!();
    for line in results::compare(&history, &row) {
        println!("{line}");
    }
    results::append(&path, &row)?;
    println!("\nzapsáno: {}", path.display());
    Ok(())
}
