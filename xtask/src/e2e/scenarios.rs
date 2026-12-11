//! Scénáře testů v prohlížeči; každý odkazuje na kontrolní bod (`docs/testing-iphone.md`) nebo issue.

use anyhow::{Result, bail};

use super::{Ctx, Outcome, Scenario, seed};

/// Všechny scénáře v pořadí spuštění.
pub fn all() -> Vec<(&'static str, Scenario)> {
    vec![
        ("historie_nacte_jizdy", historie_nacte_jizdy),
        ("historie_po_ulozeni_nahore", |c| historie_navrat(c, 0.0, "Uložit")),
        ("historie_po_ulozeni_uprostred", |c| historie_navrat(c, 0.4, "Uložit")),
        ("historie_zpet_dole", |c| historie_navrat(c, 0.95, "Zpět")),
        ("historie_filtr_zustane", historie_filtr_zustane),
        ("historie_po_smazani_nahore", historie_po_smazani_nahore),
        ("typ_3031_sor", typ_3031_sor),
        ("typ_rucni_prezije", typ_rucni_prezije),
        ("typ_zmena_cisla", typ_zmena_cisla),
        ("typ_vymazany", typ_vymazany),
        ("typ_bez_cisla", typ_bez_cisla),
        ("cislo_z_mezer", cislo_z_mezer),
    ]
}

fn js_str(s: &str) -> String {
    serde_json::to_string(s).expect("řetězec")
}

/// Text řádku jízdy v Historii podle nástupní zastávky.
fn row_text(ctx: &Ctx, board: &str) -> Result<String> {
    let b = js_str(&format!("{board} →"));
    ctx.wait(&format!("[...document.querySelectorAll('.ride-row')].some(r => r.querySelector('.ride-stops').textContent.startsWith({b}))"))?;
    ctx.js_text(&format!(
        "return [...document.querySelectorAll('.ride-row')].find(r => r.querySelector('.ride-stops').textContent.startsWith({b})).textContent"
    ))
}

/// Otevře úpravu jízdy podle nástupní zastávky.
fn open_ride(ctx: &Ctx, board: &str) -> Result<()> {
    row_text(ctx, board)?;
    let b = js_str(&format!("{board} →"));
    ctx.safari.exec(&format!(
        "[...document.querySelectorAll('.ride-row')].find(r => r.querySelector('.ride-stops').textContent.startsWith({b})).click();"
    ))?;
    ctx.wait("document.querySelector('section.edit')")
}

/// Vyplní pole formuláře podle popisku (vyvolá `input`, jako by uživatel psal).
fn fill(ctx: &Ctx, label: &str, value: &str) -> Result<()> {
    let (l, v) = (js_str(label), js_str(value));
    let found = ctx.safari.exec(&format!(
        "const lab = [...document.querySelectorAll('label')].find(x => x.firstChild && x.firstChild.textContent.trim() === {l});
         const inp = lab && lab.querySelector('input');
         if (!inp) return false;
         inp.value = {v};
         inp.dispatchEvent(new Event('input', {{ bubbles: true }}));
         return true;"
    ))?;
    if found.as_bool() != Some(true) {
        bail!("pole „{label}“ v úpravě jízdy není");
    }
    Ok(())
}

fn save(ctx: &Ctx) -> Result<()> {
    ctx.click_text("Uložit")?;
    ctx.wait("document.querySelector('.history')")
}

fn expect_contains(text: &str, needle: &str) -> Outcome {
    if text.contains(needle) { Outcome::Pass } else { Outcome::Fail(format!("čekáno „{needle}“ v „{}“", text.trim())) }
}

/// Připravené jízdy se v Historii ukážou všechny (základ ostatních scénářů).
fn historie_nacte_jizdy(ctx: &Ctx) -> Result<Outcome> {
    ctx.open_history(&seed::history_rides(ctx.now))?;
    Ok(Outcome::Pass)
}

/// Posune Historii na `frac` výšky stránky a vrátí název první jízdy níž než 120 px od horního okraje.
fn scroll_and_pick(ctx: &Ctx, frac: f64) -> Result<String> {
    ctx.safari.exec(&format!("window.scrollTo(0, document.documentElement.scrollHeight * {frac});"))?;
    // Krátká pauza na dokončení posunu (není stav, na který by šlo čekat).
    std::thread::sleep(std::time::Duration::from_millis(300));
    ctx.js_text(
        "const r = [...document.querySelectorAll('.ride-row')].find(r => r.getBoundingClientRect().top > 120);
         const t = r.querySelector('.ride-stops').textContent; r.click(); return t;",
    )
}

/// #49: úprava se otevře nahoře a po návratu je upravená jízda celá vidět.
fn historie_navrat(ctx: &Ctx, frac: f64, action: &str) -> Result<Outcome> {
    ctx.open_history(&seed::history_rides(ctx.now))?;
    let picked = scroll_and_pick(ctx, frac)?;
    ctx.wait("document.querySelector('section.edit')")?;
    let y = ctx.js_text("return Math.round(window.scrollY)")?;
    if y != "0" {
        return Ok(Outcome::Fail(format!("úprava jízdy otevřená posunutá (scrollY {y})")));
    }
    ctx.safari.exec("window.scrollTo(0, document.documentElement.scrollHeight);")?;
    ctx.click_text(action)?;
    ctx.wait("document.querySelector('.history')")?;
    let p = js_str(&picked);
    let visible = format!(
        "(() => {{ const r = [...document.querySelectorAll('.ride-row')].find(r => r.querySelector('.ride-stops').textContent === {p});
           if (!r) return false; const b = r.getBoundingClientRect(); return b.top >= 0 && b.bottom <= window.innerHeight; }})()"
    );
    if ctx.wait(&visible).is_err() {
        let y = ctx.js_text("return Math.round(window.scrollY)")?;
        return Ok(Outcome::Fail(format!("po „{action}“ není upravená jízda „{picked}“ vidět (scrollY {y})")));
    }
    Ok(Outcome::Pass)
}

/// #49: zvolený filtr osob přežije úpravu jízdy.
fn historie_filtr_zustane(ctx: &Ctx) -> Result<Outcome> {
    ctx.open_history(&seed::history_rides(ctx.now))?;
    scroll_and_pick(ctx, 0.5)?;
    ctx.wait("document.querySelector('section.edit')")?;
    save(ctx)?;
    let sel = ctx.js_text("const s = document.querySelector('.segmented .selected'); return s ? s.textContent : ''")?;
    Ok(if sel == "Vše" { Outcome::Pass } else { Outcome::Fail(format!("filtr po návratu „{sel}“, čekáno „Vše“")) })
}

/// #49: po smazání jízdy je Historie nahoře u nejnovějších.
fn historie_po_smazani_nahore(ctx: &Ctx) -> Result<Outcome> {
    let rides = seed::history_rides(ctx.now);
    ctx.open_history(&rides)?;
    scroll_and_pick(ctx, 0.5)?;
    ctx.wait("document.querySelector('section.edit')")?;
    ctx.click_text("Smazat jízdu")?;
    ctx.click_text("Opravdu smazat? Klepněte znovu")?;
    ctx.wait(&format!("document.querySelectorAll('.ride-row').length === {}", rides.len() - 1))?;
    let y = ctx.js_text("return Math.round(window.scrollY)")?;
    Ok(if y == "0" { Outcome::Pass } else { Outcome::Fail(format!("po smazání scrollY {y}, čekáno 0")) })
}

/// AC: DPP 3031 je SOR NS 12 electric (v provozu), ne Karosa v dílnách.
fn typ_3031_sor(ctx: &Ctx) -> Result<Outcome> {
    ctx.open_history(&seed::feature_rides(ctx.now, None))?;
    ctx.wait("document.body.textContent.includes('SOR NS 12 electric')").ok();
    Ok(expect_contains(&row_text(ctx, "Dejvická")?, "SOR NS 12 electric"))
}

/// AA: ručně přepsaný typ vozu přežije uložení.
fn typ_rucni_prezije(ctx: &Ctx) -> Result<Outcome> {
    ctx.open_history(&seed::feature_rides(ctx.now, None))?;
    open_ride(ctx, "Dejvická")?;
    fill(ctx, "Typ vozu", "Test Typ X")?;
    save(ctx)?;
    Ok(expect_contains(&row_text(ctx, "Dejvická")?, "Test Typ X"))
}

/// AA: změna jen čísla vozu vezme typ podle nového vozu (DPP 8002 = Mercedes-Benz Tourismo RHD).
fn typ_zmena_cisla(ctx: &Ctx) -> Result<Outcome> {
    ctx.open_history(&seed::feature_rides(ctx.now, None))?;
    open_ride(ctx, "Dejvická")?;
    ctx.wait("(() => { const l = [...document.querySelectorAll('label')].find(x => x.firstChild && x.firstChild.textContent.trim() === 'Typ vozu'); return l && l.querySelector('input').value.includes('SOR'); })()")?;
    fill(ctx, "Číslo vozu", "8002")?;
    save(ctx)?;
    Ok(expect_contains(&row_text(ctx, "Dejvická")?, "Mercedes-Benz Tourismo RHD"))
}

/// AA: vymazaný ruční typ vrátí typ z vozového parku.
fn typ_vymazany(ctx: &Ctx) -> Result<Outcome> {
    ctx.open_history(&seed::feature_rides(ctx.now, None))?;
    open_ride(ctx, "Dejvická")?;
    fill(ctx, "Typ vozu", "Test Typ X")?;
    save(ctx)?;
    open_ride(ctx, "Dejvická")?;
    fill(ctx, "Typ vozu", "")?;
    save(ctx)?;
    let row = row_text(ctx, "Dejvická")?;
    Ok(if row.contains("Test Typ X") { Outcome::Fail(format!("ruční typ zůstal: „{}“", row.trim())) } else { expect_contains(&row, "SOR NS 12 electric") })
}

/// AA: jízda bez čísla vozu s ručním typem ukazuje „vůz Tatra T3“.
fn typ_bez_cisla(ctx: &Ctx) -> Result<Outcome> {
    ctx.open_history(&seed::feature_rides(ctx.now, None))?;
    Ok(expect_contains(&row_text(ctx, "Palmovka")?, "vůz Tatra T3"))
}

/// AC: číslo vozu jen z mezer se chová jako bez čísla (žádné „vůz  ·“).
fn cislo_z_mezer(ctx: &Ctx) -> Result<Outcome> {
    ctx.open_history(&seed::feature_rides(ctx.now, None))?;
    let row = row_text(ctx, "Anděl")?;
    Ok(if row.contains("vůz") { Outcome::Fail(format!("řádek obsahuje „vůz“: „{}“", row.trim())) } else { Outcome::Pass })
}
