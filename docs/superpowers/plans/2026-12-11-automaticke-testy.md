# Automatické testy v Safari (`cargo xtask e2e`) – plán implementace

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Příkaz `cargo xtask e2e` nechá skutečné Safari projít automatizovatelné kontrolní body nad lokálním sestavením s připravenými daty a vypíše přehled, snímky a `report.md`.

**Architecture:**
- Sdílený klient WebDriveru `xtask/src/webdriver.rs` (přesunutý z `fleet/`, rozšířený).
- Modul `xtask/src/e2e/` obsahuje spuštění a přehled (`mod.rs`), připravená data (`seed.rs`) a scénáře (`scenarios.rs`).
- Sestavení přes existující `dist("/", data)`. Server `preview::serve` běží na `127.0.0.1:0` v samostatném vlákně.
- Scénáře ovládají stránku JavaScriptem přes `execute/sync` a `execute/async`.

**Tech Stack:** Rust 2024, xtask (clap, ureq 3, serde_json, anyhow, chrono), `safaridriver` (W3C WebDriver), Leptos aplikace beze změn.

**Spec:** `docs/superpowers/specs/2026-12-11-automaticke-testy-design.md` (issue #50, epic #42)

## Global Constraints

- Jen macOS. Na jiném OS `e2e` skončí chybou „e2e běží jen na macOS (Safari)“. `cargo xtask check` testy prohlížeče nespouští.
- Žádné nové závislosti v `xtask/Cargo.toml`. Base64 snímků dekódovat vlastní funkcí.
- Aplikace (`crates/app`) se kvůli testům nemění.
- Žádné přihlášení ani `pt.token`. Test nikdy nekomunikuje s Googlem.
- Bez přepínače se `e2e` chová jako `--no-data`. `--gtfs <cesta>`, `--fetch-gtfs` a `--no-data` se vylučují jako u `preview`.
- Výstup: `target/e2e/<YYYYMMDD-HHMMSS>/` se soubory `NN-nazev.png` a `report.md`. Na konzoli řádky `✓ název`, `✗ název – důvod`, `– název – přeskočeno: důvod`. Při jakémkoli ✗ nenulový kód.
- Okno 390 × 844.
- Na stav stránky čekat přes `wait_until` (dotaz v smyčce, limit 10 s). Pevné pauzy jen tam, kde není na co čekat (≤ 300 ms, s komentářem).
- Texty v češtině, commity anglicky s `(#50)`.

## Review Focus

1. Safari už ovládá jiný program. Uživatel má dostat „Safari už ovládá jiný program (jiná WebDriver session) – zavři ho a spusť znovu“, ne obecnou chybu. Test: `classify_session_error` v Task 1.
2. Připravené jízdy neodpovídají modelu, takže je aplikace tiše zahodí. Každý scénář musí selhat s „Historie ukazuje N jízd, čekáno M“, ne projít naprázdno. Test: `seed_rides_roundtrip_as_ride` v Task 2 a kontrola počtu v `open_history` v Task 3.
3. Běh mimo sezónu nebo s `--no-data`: Y i R musí hlásit „přeskočeno“, ne ✗. Test: `season_part_skipped_out_of_season` v Task 5.
4. Selhání nebo Ctrl+C uprostřed běhu nesmí nechat běžet `safaridriver` ani server. `Drop` u `Safari` session zavře a proces ukončí. Server je vlákno procesu.
5. Obsazený port 8090 (běžící `preview`) nesmí `e2e` rozbít. Server se váže na `127.0.0.1:0`.

---

### Task 1: Sdílený klient WebDriveru

**Files:**
- Move: `xtask/src/fleet/webdriver.rs` → `xtask/src/webdriver.rs`
- Modify: `xtask/src/fleet/mod.rs` (`pub mod webdriver;` pryč, `use crate::webdriver::Safari`), `xtask/src/main.rs` (`mod webdriver;`)

**Interfaces:**
- Produces:
  - `Safari::start(purpose: &str) -> Result<Safari>`. `purpose` jde do chyby na jiném OS: „{purpose} běží jen na macOS (Safari)“.
  - Metody `Safari`:
    - `get(&self, url: &str) -> Result<()>`
    - `source(&self) -> Result<String>`
    - `set_window(&self, w: u32, h: u32) -> Result<()>`
    - `exec(&self, js: &str) -> Result<serde_json::Value>`: `execute/sync`, tělo funkce s `return`.
    - `exec_async(&self, js: &str) -> Result<Value>`: `execute/async`; skript volá `done(v)`, kde `done = arguments[arguments.length-1]`.
    - `wait_until(&self, js_condition: &str, timeout: Duration) -> Result<()>`: opakuje `exec("return !!(" + cond + ")")` po 100 ms; po limitu vrátí chybu s textem podmínky.
    - `screenshot(&self) -> Result<Vec<u8>>`: PNG.
  - `pub fn base64_decode(s: &str) -> Option<Vec<u8>>`
  - `pub fn classify_session_error(msg: &str) -> &'static str`

- [ ] **Step 1: Write the failing tests** (v `webdriver.rs`, `#[cfg(test)]`)

```rust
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
}
```

- [ ] **Step 2: Run** `cargo test -p xtask webdriver`. Expected: compile FAIL (functions missing).
- [ ] **Step 3: Implement.**
  - Přesuň soubor a doplň metody z Interfaces.
  - `classify_session_error`: text obsahující `already paired` vrátí „Safari už ovládá jiný program (jiná WebDriver session) – zavři ho a spusť znovu“; cokoli jiného vrátí stávající `ENABLE_HINT`.
  - `start` použije `classify_session_error` na zprávu chyby založení session.
  - `vozovy-park` volá `Safari::start("vozovy-park")`.
- [ ] **Step 4: Run** `cargo test -p xtask`. Expected: vše PASS, včetně stávajících testů vozového parku.
- [ ] **Step 5: Commit** `refactor(xtask): shared WebDriver client with scripts, screenshots and waiting (#50)`

### Task 2: Připravená data

**Files:**
- Create: `xtask/src/e2e/seed.rs` (+ `xtask/src/e2e/mod.rs` s `pub mod seed;`), `mod e2e;` v `main.rs`

**Interfaces:**
- Produces:
  - `pub const ME: &str = "tester@example.com";`
  - `pub fn history_rides(now: DateTime<FixedOffset>) -> Vec<Ride>`: 40 jízd, `id` `h0`–`h39`, jedna denně zpětně od včerejška 7:00, `board_stop_name` „Zastávka {i}“, `alight_stop_name` „Cíl {i}“, linka 22, `route_type` 0, `status` Done, 20 min.
  - `pub fn feature_rides(now: DateTime<FixedOffset>, km_ride: Option<KmRide>) -> Vec<Ride>`. Jízdy pro AA, AC, R a S:
    - `v3031`: DPP autobus, `vehicle` „3031“, `operator` „DPP“, `route_type` 3;
    - `tatra`: bez čísla vozu, `vehicle_type` „Tatra T3“;
    - `spaces`: `vehicle` „   “;
    - počty pro skloňování: v aktuálním týdnu přesně 1 jízda (`v3031`), v aktuálním měsíci 3 až 4, celkem 5 a víc. Ostatní jízdy dát do dřívějších týdnů téhož měsíce, a pokud je dnes 1.–7. den měsíce, do předchozího měsíce s úpravou očekávaných počtů v testu.
  - `pub struct KmRide { pub route_id: String, pub board_stop_id: String, pub alight_stop_id: String }`, volitelná jízda tramvají 22 Malovanka → Národní třída.
  - `pub fn seed_script(me: &str, rides: &[Ride]) -> String`: tělo pro `exec_async`. Zapíše `localStorage['pt.me']` jako holý řetězec. Otevře `indexedDB.open('pidtracker', 1)`; v `onupgradeneeded` založí `rides` i `outbox` s `keyPath: 'id'`. Smaže a vloží jízdy (`serde_json::to_string(rides)`) a zavolá `done('ok')`, při chybě `done('chyba: …')`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn seed_rides_roundtrip_as_ride() {
    let now = chrono::FixedOffset::east_opt(3600).unwrap().with_ymd_and_hms(2026, 12, 11, 12, 0, 0).unwrap();
    let rides = history_rides(now);
    assert_eq!(rides.len(), 40);
    let json = serde_json::to_string(&rides).unwrap();
    let back: Vec<Ride> = serde_json::from_str(&json).unwrap();
    assert_eq!(back, rides);
}

#[test]
fn feature_rides_cover_checkpoints() {
    let now = /* jako výše */;
    let r = feature_rides(now, None);
    assert!(r.iter().any(|x| x.vehicle == "3031" && x.operator == "DPP"));
    assert!(r.iter().any(|x| x.vehicle.is_empty() && x.vehicle_type == "Tatra T3"));
    assert!(r.iter().any(|x| x.vehicle == "   "));
    assert!(r.len() >= 5);
}

#[test]
fn seed_script_creates_both_stores() {
    let s = seed_script(ME, &[]);
    assert!(s.contains("'rides'") && s.contains("'outbox'") && s.contains("keyPath"));
    assert!(s.contains("pt.me"));
}
```

- [ ] **Step 2: Run** `cargo test -p xtask seed`. Expected: compile FAIL.
- [ ] **Step 3: Implement** podle Interfaces. Časy přes `now` (bez `Local::now()` uvnitř), `created_at = updated_at = board_time`, `app_version` „e2e“.
- [ ] **Step 4: Run** `cargo test -p xtask seed`. Expected: PASS.
- [ ] **Step 5: Commit** `feat(xtask): seeded rides and seeding script for browser tests (#50)`

### Task 3: Příkaz `e2e`, přehled a první scénář

**Files:**
- Modify: `xtask/src/e2e/mod.rs`, `xtask/src/main.rs` (`Cmd::E2e { gtfs, fetch_gtfs, no_data }`, stejné `conflicts_with` jako `Preview`)
- Create: `xtask/src/e2e/scenarios.rs`

**Interfaces:**
- Consumes: `Safari` (Task 1), `seed` (Task 2), `dist(public_url, DataSource)`, `data_source(...)` z `main.rs` (bez přepínače `DataSource::None`), `preview::serve`.
- Produces:
  - `pub enum Outcome { Pass, Fail(String), Skip(String) }`
  - `pub struct Ctx<'a> { pub safari: &'a Safari, pub base: String, pub out_dir: PathBuf, pub has_timetable: bool, pub now: DateTime<FixedOffset>, shot_no: Cell<u32> }`
  - `Ctx::open_history(&self, rides: &[Ride]) -> Result<()>`:
    1. otevře `base`;
    2. spustí `seed_script` a stránku obnoví;
    3. přes menu otevře Historii a nastaví filtr „Vše“;
    4. `wait_until` počtu `.ride-row` == počet nesmazaných jízd, jinak `bail!("Historie ukazuje {n} jízd, čekáno {m}")`.
  - `Ctx::shot(&self, name: &str) -> Result<PathBuf>`: uloží `NN-name.png`.
  - `pub fn render_report(results: &[(String, Outcome, Option<(PathBuf, String)>)]) -> String`: markdown tabulka výsledků; pod ní sekce „K posouzení“ s obrázkem a textem kontrolního bodu.
  - `pub fn run(data: DataSource) -> Result<()>`:
    1. jiný OS než macOS → chyba;
    2. `dist("/", data)`, server na `127.0.0.1:0` ve vlákně;
    3. `Safari::start("e2e")`, `set_window(390, 844)`;
    4. scénáře postupně; chyba scénáře = `Fail`, ostatní pokračují;
    5. vypsat řádky, zapsat `report.md`; při ✗ `bail!("{n} testů selhalo")`.
  - Scénáře jsou `fn(&Ctx) -> Result<Outcome>` v seznamu `pub fn all() -> Vec<(&'static str, Scenario)>`.

- [ ] **Step 1: Write the failing test** (v `mod.rs`)

```rust
#[test]
fn report_lists_outcomes_and_review_items() {
    let r = render_report(&[
        ("historie".into(), Outcome::Pass, None),
        ("km".into(), Outcome::Skip("bez jízdního řádu".into()), None),
        ("vanoce".into(), Outcome::Pass, Some(("01-vanoce.png".into(), "I – vánoční barvy a písmo".into()))),
        ("typ".into(), Outcome::Fail("čekáno SOR".into()), None),
    ]);
    assert!(r.contains("✓") && r.contains("✗") && r.contains("přeskočeno: bez jízdního řádu"));
    assert!(r.contains("K posouzení") && r.contains("01-vanoce.png") && r.contains("I – vánoční barvy"));
}
```

- [ ] **Step 2: Run** `cargo test -p xtask report`. Expected: compile FAIL.
- [ ] **Step 3: Implement** `Outcome`, `render_report`, `Ctx`, `run`, `Cmd::E2e` a jeden scénář `historie_nacte_jizdy`: `open_history(&history_rides(now))` → `Pass`.
- [ ] **Step 4: Run** `cargo test -p xtask` (PASS), potom ručně `cargo xtask e2e`. Expected: řádek `✓ historie_nacte_jizdy`, exit 0. V `target/e2e/<čas>/` je `report.md`.
- [ ] **Step 5: Commit** `feat(xtask): e2e command running browser scenarios with report (#50)`

### Task 4: Scénáře Historie (#49) a úpravy jízdy (AA, AC)

**Files:** Modify `xtask/src/e2e/scenarios.rs`

Postup a čísla převzít ze skriptu, který chybu #49 zachytil: `/private/tmp/claude-501/s/622467200047/scratchpad/safari.mjs`. Pokud už neexistuje, platí popis ve spec.

- [ ] **Step 1: Write the scenarios.** #49 (nad `history_rides`):
  - `historie_po_ulozeni_nahore`, `historie_po_ulozeni_uprostred`, `historie_zpet_dole`: posun na 0 %, 40 % a 95 % výšky stránky; otevřít první `.ride-row` s `top > 120`. Po otevření musí být `scrollY == 0`. Po „Uložit“ nebo „Zpět“ musí být řádek se stejným `.ride-stops` celý v okně.
  - `historie_filtr_zustane`: filtr „Vše“ → upravit → uložit → `.segmented .selected` je „Vše“.
  - `historie_po_smazani_nahore`: „Smazat jízdu“ klepnout 2× → `scrollY == 0` a o jeden `.ride-row` méně.

  AA a AC (nad `feature_rides`):
  - `typ_3031_sor`: řádek jízdy `v3031` obsahuje „SOR NS 12 electric“.
  - `typ_rucni_prezije`: v úpravě `v3031` přepsat „Typ vozu“ na „Test Typ X“ → Uložit → řádek obsahuje „Test Typ X“.
  - `typ_zmena_cisla`: změnit jen číslo na „3032“ → typ je z vozového parku, ne „Test Typ X“. Konkrétní typ vozu 3032 vyhledat v `data/vozovy-park.csv` (DPP, stav `zar`).
  - `typ_vymazany`: vymazat typ → Uložit → typ z parku.
  - `typ_bez_cisla`: řádek `tatra` obsahuje „vůz Tatra T3“.
  - `cislo_z_mezer`: řádek `spaces` neobsahuje „vůz  ·“ ani „vůz ·“.
- [ ] **Step 2: Ověř, že scénáře #49 chybu zachytí.** V `crates/app/src/app.rs` dočasně zakomentuj
  `Effect::watch(... scroll_to_top ...)` a v `crates/app/src/screens/edit.rs` řádek
  `state.history_focus.set(Some(r.id.clone()));`. Spusť `cargo xtask e2e`. Expected:
  `✗ historie_po_ulozeni_uprostred` a `✗ historie_zpet_dole`. Změny vrať
  (`git checkout -- crates/app`) a ověř, že `git diff crates/app` je prázdný.
- [ ] **Step 3: Run** `cargo xtask e2e`. Expected: všechny scénáře ✓.
- [ ] **Step 4: Commit** `test(xtask): browser scenarios for history return and vehicle type editing (#49, #50)`

### Task 5: Statistiky (R, S), přepínač vzhledu (Y), O aplikaci (AB), snímky

**Files:** Modify `xtask/src/e2e/scenarios.rs`, `xtask/src/e2e/seed.rs` (konstanta `KM_RIDE`)

**Interfaces:**
- Produces: `pub fn season_today(today: NaiveDate) -> bool` v `scenarios.rs`. Používá `pid_core::season` (zjistí sezónu pro dnešek se zapnutým vzhledem a bez vynucení).

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn season_part_skipped_out_of_season() {
    assert!(season_today(NaiveDate::from_ymd_opt(2026, 12, 11).unwrap()));
    assert!(!season_today(NaiveDate::from_ymd_opt(2026, 3, 1).unwrap()));
}
```

- [ ] **Step 2: Run** `cargo test -p xtask season_part`. Expected: FAIL (missing fn). Implement, run: PASS.
- [ ] **Step 3: Najdi GTFS id pro `KM_RIDE`.** V rozbaleném feedu (`cargo xtask preview --fetch-gtfs` stáhne do `target/`, nebo `.gtfs/feed`) najdi `route_id` linky 22 v `routes.txt` a `stop_id` zastávek Malovanka a Národní třída ve směru jízdy v `stops.txt` (platform/zastávkový sloupek, kterým 22 projíždí). Zapiš je jako `pub const KM_RIDE` (tři `&str`). Expected: `ride_distance_m` pro ně vrací 3–7 km. Ověř scénářem v kroku 4.
- [ ] **Step 4: Write the scenarios.**
  - `statistiky_sklonovani` (S): Statistiky → Týden obsahuje „1“ a „jízda“, Měsíc obsahuje „jízdy“ (3–4), Celkem obsahuje „jízd“ (5+). Hledat v `.kpis` karty „Já“.
  - `statistiky_km` (R): bez jízdního řádu `Skip("bez jízdního řádu")`. Jinak:
    - prázdné období (šipka `‹` o rok zpět) má „0 km“;
    - týden s jízdou `KM_RIDE` má „N,N km“ nebo „N km“ s hodnotou 3–7.
  - `vzhled_prepinac` (Y):
    1. Nastavení → odškrtnout „Sezónní vzhled (Vánoce, Halloween)“;
    2. obnovit stránku → checkbox odškrtnutý;
    3. když `season_today`, navíc: po odškrtnutí zmizí sezónní třída na `<html>` nebo `<body>` i sníh (konkrétní třídu zjisti v `crates/app/src/season.rs`), po zaškrtnutí se vrátí;
    4. mimo sezónu doplnit do výsledku „část v sezóně přeskočena – mimo sezónu“. Výsledek je `Pass`, nebo `Skip`, když se nedá ověřit ani uložení.
  - `o_aplikaci_zdroje` (AB): Nastavení obsahuje „Zdroje dat“, „CC BY 4.0“, „Golemio“, „Písma“, „Fira Sans“, „OFL“, „Apache 2.0“.
  - Vizuální (`Pass` + snímek + text bodu do „K posouzení“):
    - `snimek_vanoce` (`?vanoce=1`, Historie): I, J, L – vánoční barvy, písmo, sníh, ilustrace;
    - `snimek_halloween` (`?halloween=1`);
    - `snimek_stitek_linky` (Historie): M – číslo linky uprostřed štítku.
- [ ] **Step 5: Run** `cargo xtask e2e` (km „přeskočeno“) a `cargo xtask e2e --fetch-gtfs` (km ✓). Expected: žádné ✗. Snímky existují a `report.md` má sekci „K posouzení“.
- [ ] **Step 6: Commit** `test(xtask): browser scenarios for stats, seasonal toggle, about and screenshots (#50)`

### Task 6: Dokumentace

**Files:** Modify `README.md` (sekce Vývoj), `docs/testing-iphone.md`

- [ ] **Step 1: README.** Odstavec „Automatické testy v Safari (jen macOS)“:
  - jednou `safaridriver --enable` (nebo Safari → Vývojář → Povolit vzdálenou automatizaci);
  - `cargo xtask e2e` (rychle, bez jízdního řádu) a `cargo xtask e2e --fetch-gtfs` (včetně kilometrů);
  - výsledky v `target/e2e/<čas>/report.md`, snímky posoudí Claude na požádání;
  - přepisuje `dist/`;
  - Safari smí ovládat jen jeden program najednou.
- [ ] **Step 2: `docs/testing-iphone.md`.**
  - Na začátek věta, že body s poznámkou *Automaticky: `cargo xtask e2e`* stačí na telefonu jen zběžně projít.
  - Poznámku přidat k AA, AB, R, S, Y a k #49 pod AC.
  - U I, J, L, M poznámku „snímek v `report.md`, posoudí Claude“.
  - Odrážky, které automat nepokrývá (ikona na ploše, zavření a otevření aplikace, režim Letadlo, Halloween/Vánoce na ploše), zůstávají beze změny.
- [ ] **Step 3: Run** `cargo xtask check`. Expected: „všechny kontroly prošly“.
- [ ] **Step 4: Commit** `docs: browser tests in development guide and iPhone checkpoints (#50)`
