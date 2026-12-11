//! Scénáře testů v prohlížeči; každý odkazuje na kontrolní bod (`docs/testing-iphone.md`) nebo issue.

use anyhow::{Result, bail};
use chrono::NaiveDate;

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
        ("typ_109_sor", typ_109_sor),
        ("typ_psany_radek", typ_psany_radek),
        ("typ_predvyplni_po_nacteni", typ_predvyplni_po_nacteni),
        ("typ_offline", typ_offline),
        ("vyber_vozu_historicky", vyber_vozu_historicky),
        ("vyber_vozu_zmena_cisla", vyber_vozu_zmena_cisla),
        ("predvolba_podle_druhu", predvolba_podle_druhu),
        ("vyber_vozu_bez_predvolby", vyber_vozu_bez_predvolby),
        ("vyber_vozu_nove_cislo", vyber_vozu_nove_cislo),
        ("vyber_vozu_nova_linka", vyber_vozu_nova_linka),
        ("statistiky_vozy_dvou_dopravcu", statistiky_vozy_dvou_dopravcu),
        ("statistiky_sklonovani", statistiky_sklonovani),
        ("statistiky_km", statistiky_km),
        ("vzhled_prepinac", vzhled_prepinac),
        ("o_aplikaci_zdroje", o_aplikaci_zdroje),
        ("snimek_vanoce", snimek_vanoce),
        ("snimek_halloween", snimek_halloween),
        ("snimek_stitek_linky", snimek_stitek_linky),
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
    // Aplikace nemá plynulé posouvání, `scrollTo` je okamžité.
    ctx.safari.exec(&format!("window.scrollTo(0, document.documentElement.scrollHeight * {frac});"))?;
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
    // Historie odscrolluje se zpožděním (jako po úpravě), proto sledovat posun ještě 1 s.
    for _ in 0..10 {
        let y = ctx.js_text("return Math.round(window.scrollY)")?;
        if y != "0" {
            return Ok(Outcome::Fail(format!("po smazání scrollY {y}, čekáno 0")));
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Ok(Outcome::Pass)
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
/// Po obnově vozového parku (`data/vozovy-park.csv`) ověř, že 8002 je u DPP pořád jediný vůz
/// v provozu (`zar`) a jiného typu než 3031; jinak vyber jiné číslo.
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
    // Kontrola, že se údaje o voze vůbec vykreslují (jinak by test prošel naprázdno).
    let with_number = row_text(ctx, "Dejvická")?;
    if !with_number.contains("vůz 3031") {
        return Ok(Outcome::Fail(format!("u jízdy s číslem chybí „vůz 3031“: „{}“", with_number.trim())));
    }
    let row = row_text(ctx, "Anděl")?;
    if row.contains("vůz") {
        return Ok(Outcome::Fail(format!("řádek obsahuje „vůz“: „{}“", row.trim())));
    }
    // Detail (úprava jízdy): bez typu a odkazu na vůz, jako jízda bez čísla.
    open_ride(ctx, "Anděl")?;
    let detail = ctx.js_text("return document.querySelector('section.edit').textContent")?;
    Ok(if detail.contains("Typ:") || detail.contains("seznam-autobusu.cz ↗") {
        Outcome::Fail(format!("detail ukazuje údaje o voze: „{}“", detail.trim()))
    } else {
        Outcome::Pass
    })
}

/// Hodnota pole „Typ vozu“ v otevřené úpravě jízdy.
const TYPE_VALUE: &str = "(() => { const l = [...document.querySelectorAll('label')].find(x => x.firstChild && x.firstChild.textContent.trim() === 'Typ vozu'); return l ? l.querySelector('input').value : null; })()";

/// Řádek „Typ: …“ v úpravě jízdy (prázdný, když není).
const TYPE_LINE: &str = "return [...document.querySelectorAll('section.edit p')].map(p => p.textContent.trim()).find(t => t.startsWith('Typ:')) || ''";

/// AC: DPP 109 je SOR TNS 18 (výroba 2022), ne historický Ringhoffer stejného čísla.
fn typ_109_sor(ctx: &Ctx) -> Result<Outcome> {
    ctx.open_history(&seed::vehicle_rides(ctx.now))?;
    ctx.wait("document.body.textContent.includes('SOR TNS 18')").ok();
    let row = row_text(ctx, "Florenc")?;
    if row.contains("Ringhoffer") {
        return Ok(Outcome::Fail(format!("historický vůz: „{}“", row.trim())));
    }
    if let o @ Outcome::Fail(_) = expect_contains(&row, "SOR TNS 18") {
        return Ok(o);
    }
    open_ride(ctx, "Florenc")?;
    Ok(expect_contains(&ctx.js_text(TYPE_LINE)?, "Typ: SOR TNS 18 · výroba 2022"))
}

/// AC: při psaní nového typu ukazuje řádek „Typ: …“ psaný typ, bez roku starého vozu.
fn typ_psany_radek(ctx: &Ctx) -> Result<Outcome> {
    ctx.open_history(&seed::feature_rides(ctx.now, None))?;
    open_ride(ctx, "Dejvická")?;
    ctx.wait(&format!("({TYPE_VALUE} || '').includes('SOR')"))?;
    fill(ctx, "Typ vozu", "Škoda 15T")?;
    let line = ctx.js_text(TYPE_LINE)?;
    Ok(if line == "Typ: Škoda 15T" { Outcome::Pass } else { Outcome::Fail(format!("čekáno „Typ: Škoda 15T“, je „{line}“")) })
}

/// AC: úprava jízdy otevřená dřív, než se načte vozový park, si typ po načtení sama předvyplní.
/// Vozový park se zpozdí na serveru; service worker a jeho cache se předem smažou, jinak by
/// vozový park přišel hned z cache.
fn typ_predvyplni_po_nacteni(ctx: &Ctx) -> Result<Outcome> {
    ctx.open_history(&seed::feature_rides(ctx.now, None))?;
    reset_service_worker(ctx)?;
    ctx.faults.set_slow("/data/vozovy-park.json", std::time::Duration::from_secs(6));
    ctx.open("")?;
    ctx.menu("Historie")?;
    ctx.click_text("Vše")?;
    open_ride(ctx, "Dejvická")?;
    let before = ctx.safari.exec(&format!("return {TYPE_VALUE}"))?;
    if before.as_str() != Some("") {
        return Ok(Outcome::Fail(format!("vozový park se načetl dřív, než se otevřela úprava (pole: {before})")));
    }
    if ctx.wait(&format!("({TYPE_VALUE} || '').includes('SOR NS 12 electric')")).is_err() {
        let now = ctx.safari.exec(&format!("return {TYPE_VALUE}"))?;
        return Ok(Outcome::Fail(format!("pole se po načtení vozového parku nepředvyplnilo (je {now})")));
    }
    Ok(Outcome::Pass)
}

/// V nabídce „Který vůz?“ vybere volbu začínající `prefix` (vyvolá `change`, jako uživatel).
fn choose_vehicle(ctx: &Ctx, prefix: &str) -> Result<()> {
    let p = js_str(prefix);
    let select = "(() => { const l = [...document.querySelectorAll('label')].find(x => x.firstChild && x.firstChild.textContent.trim() === 'Který vůz?'); return l && l.querySelector('select'); })()";
    ctx.wait(&format!("{select} && [...{select}.options].some(o => o.textContent.startsWith({p}))"))
        .map_err(|_| anyhow::anyhow!("nabídka „Který vůz?“ s volbou „{prefix}“ není"))?;
    ctx.safari.exec(&format!(
        "const s = {select}; const o = [...s.options].find(o => o.textContent.startsWith({p}));
         s.value = o.value; s.dispatchEvent(new Event('change', {{ bubbles: true }})); return true;"
    ))?;
    Ok(())
}

/// #48: u čísla s víc vozy jde vybrat historický vůz; uloží se jeho typ, rok a odkaz, ne SPZ autobusu.
fn vyber_vozu_historicky(ctx: &Ctx) -> Result<Outcome> {
    ctx.open_history(&seed::choice_rides(ctx.now))?;
    open_ride(ctx, "Náměstí Míru")?;
    choose_vehicle(ctx, "Tatra T1")?;
    save(ctx)?;
    let row = row_text(ctx, "Náměstí Míru")?;
    if row.contains("7AC 3380") {
        return Ok(Outcome::Fail(format!("u historického vozu zůstala SPZ autobusu: „{}“", row.trim())));
    }
    if let o @ Outcome::Fail(_) = expect_contains(&row, "Tatra T1 (1952)") {
        return Ok(o);
    }
    open_ride(ctx, "Náměstí Míru")?;
    let href = ctx.js_text("const a = [...document.querySelectorAll('section.edit a')].find(a => a.textContent.includes('seznam-autobusu.cz')); return a ? a.href : ''")?;
    Ok(expect_contains(&href, "seznam-autobusu.cz/vuz/"))
}

/// #48: změna čísla a výběr historického vozu v téže úpravě: SPZ předvoleného vozu se neuloží.
fn vyber_vozu_zmena_cisla(ctx: &Ctx) -> Result<Outcome> {
    ctx.open_history(&seed::choice_rides(ctx.now))?;
    open_ride(ctx, "Muzeum")?;
    ctx.wait(&format!("({TYPE_VALUE} || '').includes('Iveco')"))?;
    fill(ctx, "Číslo vozu", "5002")?;
    choose_vehicle(ctx, "Tatra T1")?;
    save(ctx)?;
    let row = row_text(ctx, "Muzeum")?;
    if row.contains("7AC 3380") || row.contains("1AD K300") {
        return Ok(Outcome::Fail(format!("uložila se SPZ jiného vozu: „{}“", row.trim())));
    }
    Ok(expect_contains(&row, "Tatra T1 (1952)"))
}

/// #48: bez předvolby (dva rovnocenné vozy) nabídka ukazuje „— vyberte —“ a první vůz jde vybrat.
fn vyber_vozu_bez_predvolby(ctx: &Ctx) -> Result<Outcome> {
    ctx.open_history(&seed::choice_rides(ctx.now))?;
    open_ride(ctx, "Hostivař")?;
    let select = "(() => { const l = [...document.querySelectorAll('label')].find(x => x.firstChild && x.firstChild.textContent.trim() === 'Který vůz?'); return l && l.querySelector('select'); })()";
    ctx.wait(select).map_err(|_| anyhow::anyhow!("nabídka „Který vůz?“ není"))?;
    let shown = ctx.js_text(&format!("const s = {select}; return s.options[s.selectedIndex].textContent"))?;
    if shown != "— vyberte —" {
        return Ok(Outcome::Fail(format!("bez předvolby nabídka ukazuje „{shown}“")));
    }
    let first = ctx.js_text(&format!("return {select}.options[1].textContent"))?;
    let first_type = first.split(" (").next().unwrap_or_default().to_string();
    choose_vehicle(ctx, &first)?;
    Ok(expect_contains(&ctx.js_text(&format!("return {TYPE_VALUE}"))?, &first_type))
}

/// Text volby, kterou nabídka „Který vůz?“ právě ukazuje (prázdný, když nabídka není).
const SHOWN_CHOICE: &str = "const l = [...document.querySelectorAll('label')].find(x => x.firstChild && x.firstChild.textContent.trim() === 'Který vůz?');
     const s = l && l.querySelector('select'); return s ? s.options[s.selectedIndex].textContent : '';";

/// #48: po změně čísla (bez výběru) nabídka ukazuje vůz, který se uloží, ne vůz podle starého typu.
fn vyber_vozu_nove_cislo(ctx: &Ctx) -> Result<Outcome> {
    ctx.open_history(&seed::choice_rides(ctx.now))?;
    open_ride(ctx, "Želivského")?;
    fill(ctx, "Číslo vozu", "4161")?;
    ctx.wait("document.body.textContent.includes('Siemens M1B.1')")
        .map_err(|_| anyhow::anyhow!("nabídka pro 4161 se neukázala"))?;
    let shown = ctx.js_text(SHOWN_CHOICE)?;
    if !shown.starts_with("Siemens M1B.1") {
        return Ok(Outcome::Fail(format!("nabídka ukazuje „{shown}“, uloží se Siemens M1B.1")));
    }
    save(ctx)?;
    Ok(expect_contains(&row_text(ctx, "Želivského")?, "Siemens M1B.1"))
}

/// #48: změna linky z autobusu na tramvaj (z jízdního řádu) mění předvolbu v nabídce hned.
fn vyber_vozu_nova_linka(ctx: &Ctx) -> Result<Outcome> {
    if !ctx.has_timetable {
        return Ok(Outcome::Skip("bez jízdního řádu (spusť s --gtfs nebo --fetch-gtfs)".into()));
    }
    ctx.open_history(&seed::choice_rides(ctx.now))?;
    open_ride(ctx, "Muzeum")?;
    ctx.wait("document.body.textContent.includes('Iveco Streetway 12M (2024)')")?;
    fill(ctx, "Linka", "22")?;
    if ctx.wait(&format!("(() => {{ {SHOWN_CHOICE} }})().startsWith('Siemens M1A.1')")).is_err() {
        return Ok(Outcome::Fail(format!("tramvajová linka, nabídka ukazuje „{}“", ctx.js_text(SHOWN_CHOICE)?)));
    }
    Ok(Outcome::Pass)
}

/// #48: autobusová jízda s číslem, které má i metro, ukazuje autobus.
fn predvolba_podle_druhu(ctx: &Ctx) -> Result<Outcome> {
    ctx.open_history(&seed::choice_rides(ctx.now))?;
    ctx.wait("document.body.textContent.includes('Iveco Streetway 12M')").ok();
    let row = row_text(ctx, "Muzeum")?;
    if row.contains("Siemens") {
        return Ok(Outcome::Fail(format!("autobusová jízda ukazuje metro: „{}“", row.trim())));
    }
    if let o @ Outcome::Fail(_) = expect_contains(&row, "Iveco Streetway 12M") {
        return Ok(o);
    }
    // Nabídka v úpravě ukazuje předvolený vůz (hodnota nastavená až s volbami).
    open_ride(ctx, "Muzeum")?;
    let shown = ctx.js_text(
        "const l = [...document.querySelectorAll('label')].find(x => x.firstChild && x.firstChild.textContent.trim() === 'Který vůz?');
         const s = l && l.querySelector('select'); return s ? s.options[s.selectedIndex].textContent : '';",
    )?;
    Ok(expect_contains(&shown, "Iveco Streetway 12M"))
}

/// Odregistruje service worker a smaže jeho cache (stav jako před první návštěvou nové verze).
fn reset_service_worker(ctx: &Ctx) -> Result<()> {
    let r = ctx.safari.exec_async(
        "navigator.serviceWorker.getRegistrations()
           .then(rs => Promise.all(rs.map(r => r.unregister())))
           .then(() => caches.keys()).then(ks => Promise.all(ks.map(k => caches.delete(k))))
           .then(() => done('ok'), e => done(String(e)));",
    )?;
    if r.as_str() != Some("ok") {
        bail!("smazání service workeru selhalo: {r}");
    }
    Ok(())
}

/// AC: první otevření nové verze offline (server neodpovídá, jako režim Letadlo): typy vozů jsou
/// vidět, protože vozový park service worker přednačetl při instalaci. Stránka se před tím
/// načte jen jednou online a bez service workeru, takže se vozový park do cache nedostane
/// jinak než přednačtením.
fn typ_offline(ctx: &Ctx) -> Result<Outcome> {
    ctx.open_history(&seed::feature_rides(ctx.now, None))?;
    reset_service_worker(ctx)?;
    ctx.open("")?;
    let r = ctx.safari.exec_async("navigator.serviceWorker.ready.then(() => done('ok'), e => done(String(e)));")?;
    if r.as_str() != Some("ok") {
        return Ok(Outcome::Fail(format!("service worker: {r}")));
    }
    ctx.faults.offline.store(true, std::sync::atomic::Ordering::SeqCst);
    ctx.open("")?;
    ctx.menu("Historie")?;
    ctx.click_text("Vše")?;
    ctx.wait("document.body.textContent.includes('SOR NS 12 electric')").ok();
    let row = row_text(ctx, "Dejvická")?;
    ctx.faults.offline.store(false, std::sync::atomic::Ordering::SeqCst);
    Ok(expect_contains(&row, "SOR NS 12 electric"))
}

/// AC: „Nejčastější vozy“ – stejné číslo u dvou dopravců jsou dva řádky, každý se svým typem.
fn statistiky_vozy_dvou_dopravcu(ctx: &Ctx) -> Result<Outcome> {
    ctx.open_history(&seed::vehicle_rides(ctx.now))?;
    ctx.menu("Statistiky")?;
    ctx.wait("document.querySelector('.stats')")?;
    ctx.click_text("Celkem")?;
    let items = "[...document.querySelectorAll('h4')].find(h => h.textContent === 'Nejčastější vozy')";
    ctx.wait(&format!("{items} && document.body.textContent.includes('Mercedes-Benz Tourismo RHD')")).ok();
    let rows = ctx.safari.exec(&format!(
        "const h = {items}; return h ? [...h.nextElementSibling.querySelectorAll('.count-name')].map(e => e.textContent).filter(t => t.startsWith('8002')) : []"
    ))?;
    let rows: Vec<String> = rows.as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
    let ok = rows.len() == 2
        && rows.iter().any(|r| r.contains("Mercedes-Benz Tourismo RHD"))
        && rows.iter().any(|r| r.contains("Iveco Crossway LE LINE 12M"));
    Ok(if ok { Outcome::Pass } else { Outcome::Fail(format!("řádky s vozem 8002: {rows:?}")) })
}

/// Je dnes sezónní vzhled (Vánoce, Halloween) při zapnutém přepínači a bez vynucení?
pub fn season_today(today: NaiveDate) -> bool {
    pid_core::season::effective_season(None, true, today).is_some()
}

/// Statistiky → období (Týden, Celkem…) a karta „Já“: (počet jízd, slovo, kilometry).
fn my_kpis(ctx: &Ctx) -> Result<(String, String, String)> {
    let v = ctx.safari.exec(
        "const c = [...document.querySelectorAll('.stats-grid .card')].find(c => c.querySelector('h3').textContent === 'Já');
         if (!c) return null;
         const d = [...c.querySelectorAll('.kpis > div')];
         return [d[0].querySelector('strong').textContent, d[0].querySelector('span').textContent, d[2].querySelector('strong').textContent];",
    )?;
    let a = v.as_array().filter(|a| a.len() == 3).ok_or_else(|| anyhow::anyhow!("karta „Já“ ve statistikách není"))?;
    let s = |i: usize| a[i].as_str().unwrap_or_default().to_string();
    Ok((s(0), s(1), s(2)))
}

/// Klepne a počká, až karta „Já“ ukáže `expected` jízd (přepočet období); vrátí její hodnoty,
/// i když se počtu nedočká (test pak ohlásí rozdíl).
fn stats_step(ctx: &Ctx, button: &str, expected: &str) -> Result<(String, String, String)> {
    ctx.click_text(button)?;
    let e = js_str(expected);
    let _ = ctx.wait(&format!(
        "(() => {{ const c = [...document.querySelectorAll('.stats-grid .card')].find(c => c.querySelector('h3').textContent === 'Já');
           return c && c.querySelector('.kpis > div strong').textContent === {e}; }})()"
    ));
    my_kpis(ctx)
}

fn open_stats(ctx: &Ctx, km: bool) -> Result<()> {
    let km = (km && ctx.has_timetable).then(seed::km_ride);
    ctx.open_history(&seed::feature_rides(ctx.now, km))?;
    ctx.menu("Statistiky")?;
    ctx.wait("document.querySelector('.stats-grid .card')")?;
    // Výchozí je souhrn „Oba“; testy čtou kartu přihlášeného uživatele.
    ctx.click_text("Já")?;
    ctx.wait("[...document.querySelectorAll('.stats-grid .card h3')].some(h => h.textContent === 'Já')")?;
    Ok(())
}

/// S: skloňování „jízda / jízdy / jízd“ a R: „0 km“ v prázdném období.
fn statistiky_sklonovani(ctx: &Ctx) -> Result<Outcome> {
    open_stats(ctx, false)?;
    // Týden: tento 1, minulý 3, před 2 týdny 0 (a „0 km“), před 3 týdny 2; celkem 6 (seed::feature_rides).
    let steps = [
        ("tento týden", "Týden", "1", "jízda"),
        ("minulý týden", "‹", "3", "jízdy"),
        ("před 2 týdny", "‹", "0", "jízd"),
        ("před 3 týdny", "‹", "2", "jízdy"),
        ("celkem", "Celkem", "6", "jízd"),
    ];
    let mut problems = Vec::new();
    for (what, button, n, word) in steps {
        let got = stats_step(ctx, button, n)?;
        if got.0 != n || got.1 != word {
            problems.push(format!("{what}: „{} {}“, čekáno „{n} {word}“", got.0, got.1));
        }
        if n == "0" && got.2 != "0 km" {
            problems.push(format!("{what}: „{}“, čekáno „0 km“", got.2));
        }
    }
    Ok(if problems.is_empty() { Outcome::Pass } else { Outcome::Fail(problems.join("; ")) })
}

/// „4,9 km“ / „12 km“ → kilometry; pod 10 km musí být desetinná čárka (R).
pub fn check_km_label(label: &str) -> Result<f64, String> {
    let num = label.strip_suffix(" km").ok_or_else(|| format!("„{label}“ nekončí „ km“"))?;
    let v: f64 = num.replace(['\u{a0}', ' '], "").replace(',', ".").parse().map_err(|_| format!("„{label}“ není číslo"))?;
    if v < 10.0 && !num.contains(',') {
        return Err(format!("„{label}“: pod 10 km chybí desetinná čárka"));
    }
    Ok(v)
}

/// R: jízda 22 Malovanka → Národní třída má 3–7 km (jen s jízdním řádem).
fn statistiky_km(ctx: &Ctx) -> Result<Outcome> {
    if !ctx.has_timetable {
        return Ok(Outcome::Skip("bez jízdního řádu (spusť s --fetch-gtfs)".into()));
    }
    open_stats(ctx, true)?;
    stats_step(ctx, "Týden", "1")?;
    let (_, _, km) = stats_step(ctx, "‹", "3")?;
    Ok(match check_km_label(&km) {
        Ok(v) if (3.0..=7.0).contains(&v) => Outcome::Pass,
        Ok(_) => Outcome::Fail(format!("minulý týden „{km}“, čekáno 3–7 km (22 Malovanka → Národní třída)")),
        Err(e) => Outcome::Fail(e),
    })
}

const SEASON_CHECKBOX: &str = "[...document.querySelectorAll('label.check')].find(l => l.textContent.includes('Sezónní vzhled')).querySelector('input')";
const SEASON_OFF: &str = "!document.documentElement.classList.contains('vanoce') && !document.documentElement.classList.contains('halloween') && !document.querySelector('.snow')";

/// Y: odškrtnutí sezónního vzhledu se uloží a vydrží obnovení; v sezóně se vzhled hned vypne a vrátí.
fn vzhled_prepinac(ctx: &Ctx) -> Result<Outcome> {
    // Sezóna podle pražského data jako v aplikaci, ne podle času Macu.
    let in_season = season_today(ctx.now.with_timezone(&pid_core::time::TZ).date_naive());
    ctx.open("")?;
    ctx.menu("Nastavení")?;
    ctx.wait(SEASON_CHECKBOX)?;
    if ctx.safari.exec(&format!("return {SEASON_CHECKBOX}.checked"))?.as_bool() != Some(true) {
        ctx.safari.exec(&format!("{SEASON_CHECKBOX}.click();"))?;
    }
    if in_season && ctx.wait(&format!("!({SEASON_OFF})")).is_err() {
        return Ok(Outcome::Fail("v sezóně se zapnutým přepínačem není sezónní vzhled".into()));
    }
    ctx.safari.exec(&format!("{SEASON_CHECKBOX}.click();"))?;
    if in_season && ctx.wait(SEASON_OFF).is_err() {
        return Ok(Outcome::Fail("po odškrtnutí zůstal sezónní vzhled (třída nebo sníh)".into()));
    }
    ctx.open("")?;
    ctx.menu("Nastavení")?;
    ctx.wait(SEASON_CHECKBOX)?;
    if ctx.safari.exec(&format!("return {SEASON_CHECKBOX}.checked"))?.as_bool() != Some(false) {
        return Ok(Outcome::Fail("po obnovení stránky je přepínač zase zaškrtnutý".into()));
    }
    if in_season && ctx.safari.exec(&format!("return {SEASON_OFF}"))?.as_bool() != Some(true) {
        return Ok(Outcome::Fail("po obnovení stránky se sezónní vzhled vrátil".into()));
    }
    ctx.safari.exec(&format!("{SEASON_CHECKBOX}.click();"))?;
    if in_season && ctx.wait(&format!("!({SEASON_OFF})")).is_err() {
        return Ok(Outcome::Fail("po zaškrtnutí se sezónní vzhled nevrátil".into()));
    }
    Ok(if in_season {
        Outcome::Pass
    } else {
        Outcome::Skip("uložení přepínače prošlo; okamžité vypnutí vzhledu jde ověřit jen v sezóně".into())
    })
}

/// AB: Nastavení → O aplikaci uvádí zdroje dat a písma s licencemi.
fn o_aplikaci_zdroje(ctx: &Ctx) -> Result<Outcome> {
    ctx.open("")?;
    ctx.menu("Nastavení")?;
    ctx.wait("document.body.textContent.includes('Zdroje dat')")?;
    let text = ctx.js_text("return document.querySelector('main.app').textContent")?;
    let missing: Vec<_> =
        ["Zdroje dat", "CC BY 4.0", "Golemio", "Písma", "Fira Sans", "OFL", "Apache 2.0"].into_iter().filter(|t| !text.contains(t)).collect();
    Ok(if missing.is_empty() { Outcome::Pass } else { Outcome::Fail(format!("chybí: {}", missing.join(", "))) })
}

/// Historie s připravenými jízdami ve vzhledu podle dotazu a snímek k posouzení.
fn history_shot(ctx: &Ctx, query: &str, name: &str, checkpoint: &str) -> Result<Outcome> {
    ctx.open_history(&seed::history_rides(ctx.now))?;
    ctx.open(query)?;
    ctx.menu("Historie")?;
    ctx.wait("document.querySelector('.history .ride-row')")?;
    // Sníh a písma se dokreslují animací; krátká pauza před snímkem.
    std::thread::sleep(std::time::Duration::from_millis(800));
    ctx.review(name, checkpoint)?;
    Ok(Outcome::Pass)
}

/// I, J, L: vánoční vzhled (vynucený `?vanoce=1`).
fn snimek_vanoce(ctx: &Ctx) -> Result<Outcome> {
    history_shot(ctx, "?vanoce=1", "vanoce", "I, J, L – vánoční barvy (krémové pozadí, červená a zelená), vánoční písmo na nadpisu, \
        v liště a na štítcích, časy a zastávky v běžném písmu; za obsahem padá sníh; vpravo u nadpisu Historie malý obrázek s dárky.")
}

/// Halloween (vynucený `?halloween=1`).
fn snimek_halloween(ctx: &Ctx) -> Result<Outcome> {
    history_shot(ctx, "?halloween=1", "halloween", "I – `?halloween=1`: tmavý halloweenský vzhled, pavouk, 🎃; bez sněhu a bez vánočních obrázků.")
}

/// M: číslo linky uprostřed štítku (vzhled podle dnešního data, v sezóně tedy sezónní).
fn snimek_stitek_linky(ctx: &Ctx) -> Result<Outcome> {
    history_shot(ctx, "", "stitek-linky", "M – v Historii je číslo linky (22) ve štítku vodorovně i svisle uprostřed.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn season_part_skipped_out_of_season() {
        assert!(season_today(NaiveDate::from_ymd_opt(2026, 12, 11).unwrap()));
        assert!(!season_today(NaiveDate::from_ymd_opt(2026, 3, 1).unwrap()));
    }

    #[test]
    fn km_label_needs_decimal_comma_below_10() {
        assert_eq!(check_km_label("4,9 km"), Ok(4.9));
        assert_eq!(check_km_label("12 km"), Ok(12.0));
        assert!(check_km_label("4.9 km").is_err());
        assert!(check_km_label("5 km").is_err());
    }
}
