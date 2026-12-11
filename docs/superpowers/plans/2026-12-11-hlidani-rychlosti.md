# Hlídání rychlosti (`cargo xtask perf`) – plán implementace

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `cargo xtask perf` změří časy hlavních operací aplikace v Safari, připíše je do `perf/vysledky.csv` a upozorní na zpomalení proti minulému buildu ze stejného Macu.

**Architecture:**
- Aplikace dostane měřicí značky (`util::perf_mark`, `util::perf_measure`).
- xtask modul `perf/` má dvě části:
  - `results.rs`: CSV, medián a porovnání, čisté funkce s testy;
  - `mod.rs`: běh v Safari přes `e2e::Ctx`.
- Data připravuje `e2e::seed::many_rides`.

**Tech Stack:** Rust 2024, Leptos (web-sys `Performance`), xtask (serde_json, csv, chrono), safaridriver.

**Spec:** `docs/superpowers/specs/2026-12-11-hlidani-rychlosti-design.md` (#51)

## Global Constraints

- Jen macOS. Jízdní řád je povinný: bez `--gtfs`/`--fetch-gtfs` chyba „perf potřebuje jízdní řád: --fetch-gtfs nebo --gtfs <cesta>“.
- Sestavení bez Google Client ID (`dist("/", data, false)`).
- Žádné nové crate závislosti. V app jen nové web-sys feature `Performance`.
- 1 zahřívací + 5 měřených opakování, medián v celých ms.
- `perf/vysledky.csv` s hlavičkou `build,datum,pocitac,jizdni_rad,spusteni_ms,jizdni_rad_ms,spojeni_ms,odjezdy_ms,historie_ms,statistiky_ms`.
- Počítač: `sysctl -n hw.model`, nikdy hostname.
- Varování: `cur > prev * 1.2 && cur - prev >= 50`. Exit 0.

## Review Focus

1. Značky v aplikaci nesmí na telefonu nic rozbít, když `performance` chybí nebo `measure` selže. Tiše se ignorují. Test: kód přes `Option`/`let _`, ověří review.
2. Jiný model Macu nebo prázdný soubor: žádné porovnání, jen „první měření na Mac…“. Test `compare_skips_other_machine` v Task 2.
3. Měření `pt:spojeni`/`pt:odjezdy` se může opakovat (memo při změně zpoždění). Bere se první záznam po akci. Test nelze bez prohlížeče, ověří ruční běh.
4. Chybějící operace (např. nenalezená zastávka) nesmí zapsat nulu. Celé měření selže s chybou a nic se nepřipíše. Test `row_requires_all_values` v Task 2.
5. CSV se zapisuje atomicky (připojením řádku, hlavička jen u nového souboru).

---

### Task 1: Měřicí značky v aplikaci

**Files:** `crates/app/Cargo.toml` (feature `Performance`), `crates/app/src/util.rs`, `crates/app/src/timetable_loader.rs`, `crates/app/src/screens/search.rs`, `crates/app/src/screens/board.rs`

**Interfaces:**
- Produces:
  - `pub fn perf_mark(name: &str)`: značka.
  - `pub fn perf_measure(name: &str, start_mark: &str)`: měření od značky do teď.

  Obojí tiše nic nedělá, když `window.performance` chybí.
- Použití značek:
  - `load()`: na začátku `perf_mark("pt:jizdni-rad:start")`, po `TimetableIndex::new` `perf_measure("pt:jizdni-rad", "pt:jizdni-rad:start")`;
  - `attempt()`: při `TtState::Ready` `perf_mark("pt:ready")`;
  - `search.rs`: kolem obou volání `ix.plan` značka `pt:spojeni:start` a měření `pt:spojeni`;
  - `board.rs`: kolem `ix.departures` v memu `rows` značka `pt:odjezdy:start` a měření `pt:odjezdy`.

- [ ] **Step 1:** Implementovat (app nemá testy v `cargo test`, ověřuje se `cargo clippy -p app --target wasm32-unknown-unknown` a ručním během v Task 3).
- [ ] **Step 2: Run** `cargo xtask check`. Expected: „všechny kontroly prošly“.
- [ ] **Step 3: Commit** `feat(app): performance marks for timetable load, journey search and departures (#51)`

### Task 2: Výsledky, medián a porovnání

**Files:** Create `xtask/src/perf/mod.rs` (`pub mod results;`), `xtask/src/perf/results.rs`; `mod perf;` v `main.rs`

**Interfaces:**
- Produces:
  - `pub const OPS: [&str; 6] = ["spusteni_ms","jizdni_rad_ms","spojeni_ms","odjezdy_ms","historie_ms","statistiky_ms"];`
  - `pub struct Row { pub build: String, pub datum: String, pub pocitac: String, pub jizdni_rad: String, pub ms: [u32; 6] }`
  - `pub fn median(v: &mut [f64]) -> f64` (prázdný vstup = panika není povolena: `f64::NAN`)
  - `pub fn row_from(build, datum, pocitac, jizdni_rad, values: &[Option<f64>; 6]) -> Result<Row>`: chybí-li hodnota, chyba s názvem operace.
  - `pub fn to_csv_line(r: &Row) -> String`, `pub fn parse_csv(text: &str) -> Vec<Row>` (řádky, které nejdou přečíst, přeskočí)
  - `pub fn compare(history: &[Row], cur: &Row) -> Vec<String>`: hledá poslední řádek se stejným `pocitac`. Vrací řádky textu:
    - „první měření na {pocitac}“, když předchozí řádek není;
    - „poznámka: jiný jízdní řád (…)“;
    - „⚠ {op}: {prev} → {cur} ms (+{p} %)“ pro zpomalení podle prahu.
  - `pub fn append(path: &Path, r: &Row) -> Result<()>`: hlavička jen pro nový soubor.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn median_odd_even() { assert_eq!(median(&mut [5.0,1.0,3.0]), 3.0); assert_eq!(median(&mut [4.0,1.0,3.0,2.0]), 2.5); }
#[test] fn row_requires_all_values() { assert!(row_from("b","d","Mac","tt",&[Some(1.0),None,Some(1.0),Some(1.0),Some(1.0),Some(1.0)]).unwrap_err().to_string().contains("jizdni_rad_ms")); }
#[test] fn csv_roundtrip() { let r = row(...); assert_eq!(parse_csv(&format!("{HEADER}\n{}\n", to_csv_line(&r))), vec![r]); }
#[test] fn compare_warns_over_20_percent_and_50_ms() {
    // prev 300 → cur 370 (+23 %, +70 ms) = varování; prev 100 → cur 140 (+40 %, jen +40 ms) = ne
}
#[test] fn compare_skips_other_machine() { /* history jen Mac15,6, cur Mac18,1 → ["první měření na Mac18,1"] */ }
#[test] fn compare_notes_other_timetable() { /* stejný Mac, jiný jizdni_rad → obsahuje „jiný jízdní řád“ */ }
```

- [ ] **Step 2: Run** `cargo test -p xtask perf`. Expected: compile FAIL.
- [ ] **Step 3: Implement.** CSV ručně (hodnoty bez čárek kromě `jizdni_rad`, který neobsahuje čárku; přesto `csv` crate pro čtení i zápis).
- [ ] **Step 4: Run** `cargo test -p xtask perf`. Expected: PASS.
- [ ] **Step 5: Commit** `feat(xtask): performance results file, median and build comparison (#51)`

### Task 3: Příkaz `perf`

**Files:** Modify `xtask/src/perf/mod.rs`, `xtask/src/e2e/mod.rs` (`Ctx::new`), `xtask/src/e2e/seed.rs` (`many_rides`), `xtask/src/main.rs` (`Cmd::Perf { gtfs, fetch_gtfs }`)

**Interfaces:**
- Consumes: `Ctx` (z #50; doplnit `pub fn new(safari, base, out_dir, has_timetable, now) -> Ctx`), `results::*`.
- Produces:
  - `pub fn many_rides(now, n: usize) -> Vec<Ride>`: n jízd, 3 denně zpětně. Každá třetí jízda nese `km_ride()` (skutečná vzdálenost), ostatní mají vymyšlená id. Test `many_rides_count_and_ids`: 500 jízd, unikátní `id`.
  - `pub fn run(root: &Path, dist: &Path) -> Result<()>`:
    - server na `127.0.0.1:0`, `Safari::start("perf")`, okno 390 × 844;
    - zahřívací kolo a 5 kol měření;
    - mediány, `row_from`, výpis tabulky a `compare`;
    - `append(root/perf/vysledky.csv)`.
- Měření v jednom kole:
  1. Vložit 500 jízd (`open_history`) a obnovit stránku. Počkat na `performance.getEntriesByName('pt:ready').length`. Přečíst `spusteni_ms` (`startTime` značky `pt:ready`) a `jizdni_rad_ms` (`duration` posledního `pt:jizdni-rad`).
  2. Historie: z menu na jinou obrazovku (Nastavení). Pak v jednom `exec_async`: `t0 = performance.now()`, klepnout na položku menu Historie, filtr Vše, a v `requestAnimationFrame` smyčce čekat na 500 `.ride-row`. Výsledek `done(performance.now() - t0)`. Pozn.: menu otevřít předem, měřit od klepnutí na položku.
  3. Statistiky: stejně, od klepnutí na „Statistiky“ přes „Celkem“ do karty, kde text „ujeto“ ukazuje nenulové km.
  4. Odjezdy: Domů → „＋ Nová jízda“. V poli „Hledat zastávku…“ napsat „Malovanka“ a klepnout na čip „Malovanka“. Čekat na `.dep-row` a vzít `duration` prvního `pt:odjezdy` po klepnutí (`performance.clearMeasures('pt:odjezdy')` před klepnutím).
  5. Spojení: menu → „Spojení“. Odkud „Malovanka“ (čip), Kam „Národní třída“ (čip), „Hledat“. Čekat na `.journey-card`, `duration` prvního `pt:spojeni` (předtím `clearMeasures`).

- [ ] **Step 1: Write the failing test** `many_rides_count_and_ids` v `seed.rs`. Run: FAIL. Implement: PASS.
- [ ] **Step 2: Implement `run` a `Cmd::Perf`.**
- [ ] **Step 3: Run** `cargo xtask perf --gtfs .gtfs/feed`. Expected:
  - tabulka 6 operací s nenulovými mediány;
  - „první měření na Mac18,1“;
  - v `perf/vysledky.csv` hlavička a 1 řádek.

  Spustit podruhé. Expected: porovnání bez varování, nebo s varováním jen při skutečném rozdílu; 2 řádky.
- [ ] **Step 4: Commit** `feat(xtask): perf command measuring app operations in Safari (#51)` (včetně `perf/vysledky.csv` s prvními měřeními).

### Task 4: Dokumentace

**Files:** `README.md`

- [ ] **Step 1:** Odstavec „Hlídání rychlosti (jen macOS)“ v sekci Vývoj:
  - příkaz;
  - co se měří;
  - 5× medián;
  - `perf/vysledky.csv` commitovat s ostatními změnami;
  - čísla z Macu ukazují trend, ne rychlost na telefonu;
  - varování > 20 % a ≥ 50 ms;
  - porovnává se jen stejný model Macu.

  Do tabulky xtask přidat `perf`.
- [ ] **Step 2: Run** `cargo xtask check`. Expected: prošly.
- [ ] **Step 3: Commit** `docs: performance checks in development guide (#51)`
