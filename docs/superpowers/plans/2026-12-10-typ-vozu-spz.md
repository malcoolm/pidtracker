# Typ vozu a SPZ ze seznam-autobusu.cz – plán implementace (#18)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Příkaz `cargo xtask vozovy-park` pomalu stáhne přes Safari vozový park dopravců PID do `data/vozovy-park.csv`. Aplikace pak u vozu ukazuje typ, rok výroby a SPZ, typ ukládá k jízdě a počítá ho ve statistikách.

**Architecture:** Stahování a parsování HTML běží v `xtask` (jen macOS, `safaridriver` přes W3C WebDriver HTTP). Výsledné CSV je v repu. `cargo xtask dist` z něj vyrobí `dist/data/vozovy-park.json`. Typy a vyhledávání (`Fleet`) jsou v `pid-core`, aby je šlo testovat. Aplikace soubor načte líně jako jízdní řád.

**Tech Stack:** Rust 2024, Leptos 0.8 (CSR/WASM), `ureq` 3, `scraper` (HTML), `csv` 1, `serde_json`, `safaridriver` (macOS).

**Spec:** `docs/superpowers/specs/2026-12-10-typ-vozu-spz-design.md`

## Global Constraints

- Mezi načtením dvou stránek webu je **pauza 30 s** (konstanta `PAGE_DELAY`; nikdy pod 20 s).
- Ochrana Websupport se **neobchází**. Na ochrannou stránku se jen čeká, ověření dokončí Safari.
- Stahuje se jen `https://seznam-autobusu.cz/seznam?prov=1&iddopravce={id}&page={n}`.
- Cache stránek je v `.vozovy-park-cache/` (v `.gitignore`), platná 7 dní, `--fresh` ji ignoruje.
- Klíčem dopravce je **přesný název z GTFS** `sub_agency_name` (= `Ride.operator`), včetně mezer (např. `ČSAD Střední Čechy , a.s.`).
- Nový sloupec Google tabulky je `vehicle_type`, 30. sloupec, `LAST_COL = "AD"`.
- Texty aplikace česky, identifikátory v kódu anglicky (jako zbytek kódu). Commity anglicky, conventional commits s `(#18)`.
- Zdroj dat v aplikaci: „seznam-autobusu.cz“.
- Práce přímo na `main`.

## Review Focus

1. **Číslo vozu je u dvou dopravců.** Například DPP 8775 a ARRIVA CITY 8775 nesmí splynout. Přesná shoda (dopravce, číslo) musí vyhrát a samotné číslo se použije jen tehdy, když je jednoznačné. Test: `Task 1 / find_ambiguous_number_without_operator_match_is_none`.
2. **Dopravce linky není majitel vozu** (subdodávka). Vůz se musí najít podle jednoznačného čísla a odkaz musí vést na dopravce vozu, ne linky. Test: `Task 1 / find_falls_back_to_unique_number` (kontroluje `site_url`).
3. **Ručně zadaná SPZ se nesmí přepsat** daty z vozového parku, ani když se ručně změní číslo vozu v téže úpravě. Test: `Task 2 / fill_keeps_manual_plate`.
4. **Vozový park není k dispozici** (offline, build bez souboru). Aplikace se musí chovat jako dosud a typ zůstane prázdný. Test: `Task 2 / fill_without_fleet_uses_history`.
5. **Stránka webu se změní nebo vrátí ochranu.** Příkaz nesmí zapsat prázdné CSV ani přepsat dobré CSV horším. Pokud dopravce, který dřív vozy měl, vrátí 0 vozů, příkaz skončí chybou bez zápisu. Test: `Task 5 / refuses_to_write_when_operator_empty`.

---

## Mapa souborů

| Soubor | Úloha |
|---|---|
| `crates/pid-core/src/fleet.rs` (nový) | `FleetFile`, `Fleet::find`, `site_url`, `vehicle_info`, `with_fleet_types` |
| `crates/pid-core/src/ride.rs` | `Ride.vehicle_type`, `known_type`, `fill_vehicle_details`, úprava `on_vehicle_changed*` |
| `crates/pid-core/src/sheet.rs` | sloupec `vehicle_type` |
| `crates/pid-core/src/stats.rs` | `by_vehicle_type`, `VehicleCount.vehicle_type` |
| `xtask/src/fleet/parse.rs` (nový) | parser stránky přehledu vozů |
| `xtask/src/fleet/data.rs` (nový) | čtení převodní tabulky, zápis CSV, převod CSV → `FleetFile` |
| `xtask/src/fleet/webdriver.rs` (nový) | minimální klient `safaridriver` |
| `xtask/src/fleet/mod.rs` (nový) | příkaz `vozovy-park`: smyčka, cache, pauzy, souhrn |
| `xtask/src/main.rs` | podpříkaz `VozovyPark`, převod do `dist/data/vozovy-park.json` v `dist()` |
| `xtask/tests/fixtures/vozovy-park/*.html` | **už v repu**: 3 skutečné stránky (Kokořínský SOK, ABOUT ME, DPP s. 1) |
| `data/vozovy-park-dopravci.csv` | **už v repu**: převodní tabulka 34 dopravců |
| `data/vozovy-park.csv`, `data/vozovy-park.meta.json` | výstup stahování (Task 9) |
| `crates/app/src/fleet_loader.rs` (nový) | načtení `data/vozovy-park.json` do `AppState.fleet` |
| `crates/app/src/state.rs`, `realtime.rs`, `screens/{home,edit,stats,settings}.rs`, `components.rs` | plnění a zobrazení |

---

### Task 1: `pid-core::fleet`: datový model a vyhledávání vozu

**Files:**
- Create: `crates/pid-core/src/fleet.rs` (testy v `#[cfg(test)] mod tests`)
- Modify: `crates/pid-core/src/lib.rs` (`pub mod fleet;`)

**Interfaces:**
- Produces:
  ```rust
  #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
  pub struct FleetFile { pub downloaded: String /* "YYYY-MM-DD" */, pub operators: Vec<FleetOperator>, pub vehicles: Vec<FleetVehicle> }
  #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
  pub struct FleetOperator { pub gtfs_name: String, pub site_id: u32 }
  #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
  pub struct FleetVehicle { pub operator: u16 /* index do operators */, pub number: String, pub vehicle_type: String, pub year: Option<u16>, pub plate: String }
  pub struct Fleet { /* FleetFile + indexy */ }
  pub struct FoundVehicle<'a> { pub vehicle: &'a FleetVehicle, pub operator: &'a FleetOperator }
  impl Fleet {
      pub fn new(file: FleetFile) -> Self;
      pub fn downloaded(&self) -> &str;
      pub fn find(&self, operator: &str, number: &str) -> Option<FoundVehicle<'_>>;
  }
  pub fn site_url(site_id: u32, number: &str) -> String;
  pub struct VehicleInfo { pub vehicle_type: String, pub year: Option<u16>, pub site_url: Option<String> }
  pub fn vehicle_info(ride: &Ride, fleet: Option<&Fleet>) -> Option<VehicleInfo>;
  pub fn with_fleet_types(rides: &[Ride], fleet: Option<&Fleet>) -> Vec<Ride>;
  ```

- [ ] **Step 1: Napiš failing testy**

  Pomocník `fn fleet() -> Fleet` s dopravci `[("Dopravní podnik hl. m. Prahy, akciová společnost",106), ("ARRIVA CITY a.s.",89), ("COMETT PLUS, spol. s r.o.",261)]` a vozy:
  DPP `9301 / Škoda 15T3 / 2014 / ""`, DPP `8775 / SOR NB 12 / 2017 / "1AB 1111"`, ARRIVA `8775 / Iveco Crossway LE CITY 12M NP / 2023 / "2BC 2222"`, COMETT `7488 / ROŠERO - P First FCLLI / 2016 / "3CD 3333"`.

  ```rust
  #[test] fn find_exact_operator_and_number() {
      let f = fleet(); let v = f.find("ARRIVA CITY a.s.", "8775").unwrap();
      assert_eq!(v.vehicle.vehicle_type, "Iveco Crossway LE CITY 12M NP"); assert_eq!(v.operator.site_id, 89);
  }
  #[test] fn find_trims_inputs() { assert!(fleet().find(" ARRIVA CITY a.s. ", " 8775 ").is_some()); }
  #[test] fn find_falls_back_to_unique_number() {
      let f = fleet(); let v = f.find("ČSAD Benešov s.r.o.", "7488").unwrap();
      assert_eq!(v.operator.gtfs_name, "COMETT PLUS, spol. s r.o.");
      assert_eq!(site_url(v.operator.site_id, &v.vehicle.number),
                 "https://seznam-autobusu.cz/seznam?prov=1&iddopravce=261&ciselnaRada=7488");
  }
  #[test] fn find_ambiguous_number_without_operator_match_is_none() { assert!(fleet().find("ČSAD Benešov s.r.o.", "8775").is_none()); }
  #[test] fn find_unknown_or_empty_is_none() { let f = fleet(); assert!(f.find("", "").is_none()); assert!(f.find("ARRIVA CITY a.s.", "1").is_none()); }
  #[test] fn vehicle_info_prefers_stored_type_and_adds_year_and_url() {
      // ride: operator DPP, vehicle "9301", vehicle_type "" → type "Škoda 15T3", year Some(2014), url Some(...iddopravce=106&ciselnaRada=9301)
      // ride s vehicle_type "Tatra T3" a vozem mimo fleet → type "Tatra T3", year None, url None
      // ride bez čísla vozu → None; fleet None a vehicle_type "" → None
  }
  #[test] fn with_fleet_types_fills_only_empty() {
      // jízda DPP 9301 s prázdným typem → "Škoda 15T3"; jízda s typem "X" zůstane "X"; jízda mimo fleet zůstane ""
  }
  #[test] fn fleet_file_json_roundtrip() { /* serde_json::to_string → from_str == původní */ }
  ```
  Ride v testech: použij existující pomocník z `crate::ride::tests` (stejně jako `stats.rs` v `operator_vehicle_tests`).

- [ ] **Step 2: Ověř, že testy padají**
  Run: `cargo test -p pid-core fleet::` → Expected: chyba kompilace (modul neexistuje).

- [ ] **Step 3: Implementuj `fleet.rs`**
  `Fleet::new` postaví `HashMap<(String, String), usize>` (trim gtfs_name, number) a `HashMap<String, Option<usize>>` podle čísla: `Some(i)` pro jediný výskyt, `None` pro víc výskytů. `find`: přesná shoda, jinak `by_number` jen při `Some`. `vehicle_info`: typ = `ride.vehicle_type` (trim, neprázdný), jinak z `find(&ride.operator, &ride.vehicle)`. Rok a URL jsou jen z `find`. `None`, když prázdné číslo vozu nebo není typ ani nález.

- [ ] **Step 4: Ověř, že testy procházejí**
  Run: `cargo test -p pid-core fleet::` → Expected: PASS.

- [ ] **Step 5: Commit**
  ```bash
  git add crates/pid-core/src/fleet.rs crates/pid-core/src/lib.rs
  git commit -m "feat(core): fleet model and vehicle lookup (#18)"
  ```

---

### Task 2: `pid-core`: typ vozu v jízdě, sloupec tabulky, pravidla plnění

**Files:**
- Modify: `crates/pid-core/src/ride.rs` (pole, `known_type`, `fill_vehicle_details`, `on_vehicle_changed`, nahradit `on_vehicle_changed_equipment` a `apply_known_plate`)
- Modify: `crates/pid-core/src/sheet.rs` (`HEADERS`, `LAST_COL`, `to_row`, čtení řádku, testy)

**Interfaces:**
- Consumes: `Fleet`, `Fleet::find` (Task 1)
- Produces:
  ```rust
  // Ride: /// Typ vozu ze seznam-autobusu.cz (#18); prázdný = neznámý.
  #[serde(default)] pub vehicle_type: String,
  pub fn known_type(rides: &[Ride], vehicle: &str) -> Option<String>; // obdoba known_plate
  /// Doplní typ a SPZ (#18). keep_plate = neprázdná SPZ jízdy je ruční a nepřepisuje se.
  pub fn fill_vehicle_details(ride: &mut Ride, fleet: Option<&Fleet>, all: &[Ride], keep_plate: bool);
  pub fn on_vehicle_changed(ride: &mut Ride, all: &[Ride], fleet: Option<&Fleet>);            // výbava + fill(keep_plate=false)
  pub fn on_vehicle_changed_keep_plate(ride: &mut Ride, all: &[Ride], fleet: Option<&Fleet>); // výbava + fill(keep_plate=true); nahrazuje on_vehicle_changed_equipment
  ```
  `apply_known_plate` se odstraní (jediný volající `realtime.rs` přejde v Task 7 na `fill_vehicle_details(.., keep_plate=true)`).

- [ ] **Step 1: Napiš failing testy** (v `ride.rs` testech; `all` neobsahuje upravovanou jízdu, nebo se filtruje podle `id` jako dnes)
  ```rust
  #[test] fn fill_type_and_plate_from_fleet() { /* DPP 8775 bez SPZ → vehicle_type "SOR NB 12", license_plate "1AB 1111" */ }
  #[test] fn fill_keeps_manual_plate() { /* license_plate "9ZZ 9999", keep_plate=true → SPZ zůstane, typ se doplní */ }
  #[test] fn fill_fleet_beats_history() { /* jiná jízda vozu 8775 má SPZ "OLD 0000"; fleet má "1AB 1111"; keep_plate=false → "1AB 1111" */ }
  #[test] fn fill_without_fleet_uses_history() { /* fleet None; jiná jízda téhož vozu má typ "Tatra T3" a SPZ "1AA 0001" → převezme obojí */ }
  #[test] fn fill_unknown_vehicle_clears_type() { /* vehicle "123456", fleet bez něj, bez historie → vehicle_type "" a SPZ "" (keep_plate=false) */ }
  #[test] fn on_vehicle_changed_keep_plate_keeps_typed_plate() { /* změna čísla na 9301, SPZ zadaná v téže úpravě "4XY 0004" → SPZ zůstane, typ "Škoda 15T3" */ }
  ```
  V `sheet.rs`: rozšiř test délek: `assert_eq!(HEADERS.len(), 30); assert_eq!(HEADERS[29], "vehicle_type"); assert_eq!(column_letter(HEADERS.len()), LAST_COL);`. Round-trip jízdy s `vehicle_type = "Škoda 15T3"`. Řádek se 29 sloupci (stará tabulka) se načte s `vehicle_type == ""`.

- [ ] **Step 2: Ověř, že testy padají** – `cargo test -p pid-core ride:: sheet::` → kompilace selže.

- [ ] **Step 3: Implementuj** podle pravidel ve specu (sekce *Uložení k jízdě*). Pořadí pro typ: fleet → `known_type` → "". Pro SPZ: (keep_plate && neprázdná) → ponechat. Jinak fleet (neprázdná) → `known_plate` → "". Historie (`known_type` / `known_plate`) bere jen jiné jízdy (`r.id != ride.id`). Uprav dosavadní testy `on_vehicle_changed*` na nové podpisy (`fleet: None` zachová dnešní chování).

- [ ] **Step 4: Ověř** – `cargo test -p pid-core` → PASS (včetně dosavadních testů).

- [ ] **Step 5: Commit** – `git commit -m "feat(core): vehicle type on ride and fill rules from fleet (#18)"`

---

### Task 3: `pid-core::stats`: typy vozů

**Files:**
- Modify: `crates/pid-core/src/stats.rs` (`PersonStats.by_vehicle_type`, `VehicleCount.vehicle_type`, `person_stats`, test v `operator_vehicle_tests`)

**Interfaces:**
- Consumes: `Ride.vehicle_type`, `known_type` (Task 2)
- Produces: `PersonStats { …, pub by_vehicle_type: Vec<(String, u32)> }`, `VehicleCount { …, pub vehicle_type: Option<String> }`. Statistiky pracují jen s `Ride.vehicle_type`. Doplnění z vozového parku udělá volající přes `with_fleet_types` (Task 1).

- [ ] **Step 1: Failing test** `aggregates_by_vehicle_type`: jízdy s typy `["Škoda 15T3","Škoda 15T3","SOR NB 12",""]` → `by_vehicle_type == [("Škoda 15T3",2),("SOR NB 12",1)]`. `by_vehicle` má u vozu `vehicle_type` z `known_type(all, …)`. Uprav existující `aggregates_by_operator_and_vehicle` o `vehicle_type: None`.
- [ ] **Step 2:** `cargo test -p pid-core stats::` → FAIL.
- [ ] **Step 3: Implementuj** (prázdný typ se nepočítá, stejně jako prázdný dopravce).
- [ ] **Step 4:** `cargo test -p pid-core` → PASS.
- [ ] **Step 5: Commit** – `git commit -m "feat(core): vehicle type statistics (#18)"`

---

### Task 4: `xtask`: parser přehledu vozů

**Files:**
- Create: `xtask/src/fleet/mod.rs` (zatím jen `pub mod parse;`), `xtask/src/fleet/parse.rs` (testy uvnitř, čtou `../../tests/fixtures/vozovy-park/*.html` přes `include_str!` relativně k souboru)
- Modify: `xtask/Cargo.toml` (`scraper = "0.24"` nebo aktuální), `xtask/src/main.rs` (`mod fleet;`)

**Interfaces:**
- Produces:
  ```rust
  #[derive(Clone, Debug, PartialEq)]
  pub struct ScrapedVehicle { pub car_id: String, pub number: String, pub vehicle_type: String, pub year: Option<u16>, pub plate: String, pub current_operator: String }
  #[derive(Debug)]
  pub struct FleetPage { pub heading_operator: String, pub vehicles: Vec<ScrapedVehicle>, pub has_next: bool }
  pub fn is_challenge(html: &str) -> bool;
  pub fn parse_page(html: &str, page: u32) -> FleetPage;
  ```

Struktura HTML (ověřeno na fixtures): každý vůz má **4 řádky** `tr.car-line` se stejným `data-car-id`. Údaje: `td.manufacturer-type` (typ), první `td.font085` (rok), `td.plates` (SPZ, první `span.value-wrap`), `td.numbers` (aktuální číslo = `span.number.bold`, jinak první `span.number`; římská přípona je v `<sup>`), `td.current-operator > b` (aktuální dopravce). Nadpis `h1` je „{název}: vozový park“. Další stránka = odkaz `href` obsahující `page={page+1}&`.

- [ ] **Step 1: Failing testy**
  ```rust
  #[test] fn parses_small_operator() {
      let p = parse_page(KOKORIN, 1);
      assert_eq!(p.heading_operator, "Kokořínský SOK"); assert!(!p.has_next);
      assert_eq!(p.vehicles.len(), 9); // 10 vozů, jeden bez e.č. se vynechá
      assert_eq!(p.vehicles[0], ScrapedVehicle { car_id: "58451".into(), number: "1357".into(),
          vehicle_type: "KHMC Mercedes-Benz Sprinter 519 BlueTEC".into(), year: Some(2016),
          plate: "3SC 3505".into(), current_operator: "Kokořínský SOK".into() });
      let v = p.vehicles.iter().find(|v| v.number == "1361").unwrap();
      assert_eq!((v.vehicle_type.as_str(), v.year, v.plate.as_str()), ("Dekstra LE 37 L CNG", Some(2022), "5SM 3234"));
  }
  #[test] fn takes_bold_number_and_strips_roman_suffix() {
      let p = parse_page(ABOUT_ME, 1);
      assert_eq!(p.vehicles.len(), 44);
      assert!(p.vehicles.iter().any(|v| v.number == "1939" && v.plate == "3SB 9906"));
      assert!(p.vehicles.iter().any(|v| v.number == "1915"));   // buňka „9992 / 1915III“
      assert!(!p.vehicles.iter().any(|v| v.number == "9992"));
  }
  #[test] fn detects_next_page() { let p = parse_page(DPP, 1); assert!(p.has_next); assert_eq!(p.vehicles.len(), 100); assert!(p.vehicles.iter().any(|v| v.number == "88")); }
  #[test] fn detects_challenge() {
      assert!(is_challenge("<html><title>Kontrolujeme váš prehliadač…</title>Checking your browser… Protected by Websupport</html>"));
      assert!(!is_challenge(KOKORIN));
  }
  ```
- [ ] **Step 2:** `cargo test -p xtask fleet::parse` → FAIL.
- [ ] **Step 3: Implementuj** pomocí `scraper` (seskupení řádků podle `data-car-id` se zachováním pořadí). `number` = úvodní číslice textu aktuálního `span.number` bez obsahu `<sup>`. Vůz bez čísla se vynechá. Text se ořízne a mezery se sloučí.
- [ ] **Step 4:** `cargo test -p xtask` → PASS.
- [ ] **Step 5: Commit** – `git commit -m "feat(xtask): parse seznam-autobusu.cz fleet pages (#18)"`

---

### Task 5: `xtask`: převodní tabulka, CSV a převod pro aplikaci

**Files:**
- Create: `xtask/src/fleet/data.rs` (testy uvnitř)
- Modify: `xtask/Cargo.toml` (`csv = "1"`, `serde`), `xtask/src/fleet/mod.rs`, `xtask/src/main.rs` (`dist()`), `.gitignore` (`/.vozovy-park-cache`)

**Interfaces:**
- Consumes: `ScrapedVehicle`, `FleetPage` (Task 4); `FleetFile`, `FleetOperator`, `FleetVehicle` (Task 1)
- Produces:
  ```rust
  pub struct OperatorRow { pub gtfs_name: String, pub site_id: u32 }
  pub fn read_operators(csv: &str) -> anyhow::Result<Vec<OperatorRow>>;          // data/vozovy-park-dopravci.csv
  pub struct FleetRow { pub operator: String, pub number: String, pub vehicle_type: String, pub year: Option<u16>, pub plate: String }
  /// Sestaví řádky: vůz patří stahovanému dopravci; duplicitní car_id u více dopravců → ponechá výskyt,
  /// kde current_operator == heading_operator dané stránky; výsledek seřazený (operator, number numericky).
  pub fn build_rows(pages: &[(OperatorRow, Vec<FleetPage>)]) -> Vec<FleetRow>;
  /// Chyba, pokud dopravce, který měl v `previous` CSV vozy, má teď 0 (Review Focus 5).
  pub fn check_not_worse(rows: &[FleetRow], previous: Option<&str>) -> anyhow::Result<()>;
  pub fn write_csv(rows: &[FleetRow]) -> String;            // hlavička: dopravce,cislo,typ,rok,spz
  pub fn read_csv(csv: &str) -> anyhow::Result<Vec<FleetRow>>;
  pub fn to_fleet_file(rows: &[FleetRow], operators: &[OperatorRow], downloaded: &str) -> FleetFile;
  ```
  Metadata: `data/vozovy-park.meta.json` = `{"stazeno": "YYYY-MM-DD"}`.
  V `dist()`: pokud existují `data/vozovy-park.csv`, `data/vozovy-park.meta.json` a `data/vozovy-park-dopravci.csv`, zapiš `dist/data/vozovy-park.json` (`serde_json` z `to_fleet_file`) a vypiš počet vozů a velikost. Pokud chybí, jen vypiš „vozový park: chybí, přeskočeno“. Pozor: zápis musí běžet i při `--no-data` a nesmí kolidovat s `gtfs_prep::write_output` (ten zapisuje jen `manifest.json` a `.pidt`).

- [ ] **Step 1: Failing testy**
  ```rust
  #[test] fn reads_operator_table_from_repo() { let ops = read_operators(include_str!("../../../data/vozovy-park-dopravci.csv")).unwrap();
      assert_eq!(ops.len(), 34); assert!(ops.iter().any(|o| o.gtfs_name == "ČSAD Střední Čechy , a.s." && o.site_id == 398)); }
  #[test] fn csv_roundtrip_and_sorting() { /* build_rows z Kokořín fixture → write_csv → read_csv == build_rows; první řádek "Kokořínský SOK s.r.o.",1357,... ; čísla řazena numericky (999 před 1000) */ }
  #[test] fn duplicate_car_keeps_current_operator() { /* stejný car_id u dvou dopravců, current_operator odpovídá heading jen u druhého → jen ten */ }
  #[test] fn refuses_to_write_when_operator_empty() { /* previous CSV má 2 vozy ABOUT ME, nové rows 0 → Err obsahující "ABOUT ME s.r.o." */ }
  #[test] fn to_fleet_file_indexes_operators() { /* operator index ukazuje na správného FleetOperator, downloaded přenesen */ }
  ```
- [ ] **Step 2:** `cargo test -p xtask fleet::data` → FAIL.
- [ ] **Step 3: Implementuj** `data.rs` a napojení v `dist()`.
- [ ] **Step 4:** `cargo test -p xtask` → PASS; `cargo xtask dist --no-data` → vypíše „vozový park: chybí, přeskočeno“ (CSV ještě neexistuje).
- [ ] **Step 5: Commit** – `git commit -m "feat(xtask): fleet CSV, operator table and dist bundling (#18)"`

---

### Task 6: `xtask vozovy-park`: Safari, cache, pauzy

**Files:**
- Create: `xtask/src/fleet/webdriver.rs`
- Modify: `xtask/src/fleet/mod.rs` (fn `run`), `xtask/src/main.rs` (podpříkaz), `xtask/Cargo.toml` (`ureq = "3"`)

**Interfaces:**
- Consumes: `parse_page`, `is_challenge` (Task 4); `read_operators`, `build_rows`, `check_not_worse`, `write_csv` (Task 5)
- Produces:
  ```rust
  // webdriver.rs
  pub struct Safari { /* child: std::process::Child, base: String, session: String */ }
  impl Safari {
      pub fn start() -> anyhow::Result<Self>;              // safaridriver --port <volný>, čeká na /status, POST /session {"capabilities":{"alwaysMatch":{"browserName":"safari"}}}
      pub fn get(&self, url: &str) -> anyhow::Result<()>;  // POST /session/{id}/url
      pub fn source(&self) -> anyhow::Result<String>;      // GET /session/{id}/source
  }
  impl Drop for Safari { /* DELETE /session/{id}, kill child */ }
  // mod.rs
  pub fn run(root: &Path, fresh: bool) -> anyhow::Result<()>;
  ```
  CLI: `cargo xtask vozovy-park [--fresh]`. Konstanty: `PAGE_DELAY = 30 s`, `CACHE_MAX_AGE = 7 dní`, `CHALLENGE_TIMEOUT = 60 s` (polling `source()` po 2 s, dokud `is_challenge`).

  Průběh `run`:
  - načti převodní tabulku,
  - pro každého dopravce stránky 1.. (cache `{root}/.vozovy-park-cache/{site_id}-{page}.html`; stránku z čerstvé cache nenačítej a nečekej),
  - pauza `PAGE_DELAY` před každým síťovým načtením kromě prvního,
  - `build_rows` → `check_not_worse(prev)` → zapiš `data/vozovy-park.csv` a `data/vozovy-park.meta.json` (dnešní datum v `pid_core::time::TZ`),
  - souhrn: počet vozů po dopravcích a dopravci s 0 vozy,
  - když existuje `.gtfs/` s `route_sub_agencies.txt`, vypiš názvy dopravců, které v tabulce chybí.

  Chyba založení session → zpráva: „Zapni v Safari: Nastavení → Pro pokročilé → Zobrazit funkce pro vývojáře; menu Vývojář → Povolit vzdálenou automatizaci (nebo jednou `safaridriver --enable`).“ Mimo macOS → `bail!("vozovy-park běží jen na macOS (Safari)")`.

- [ ] **Step 1:** Test pro čistou logiku: `fn cache_is_fresh(modified: SystemTime, now: SystemTime) -> bool` (6 dní → true, 8 dní → false). WebDriver se automaticky netestuje (spec).
- [ ] **Step 2:** `cargo test -p xtask` → FAIL (funkce chybí), pak implementuj `webdriver.rs` a `run`.
- [ ] **Step 3:** `cargo test -p xtask` → PASS; `cargo clippy -p xtask` bez varování.
- [ ] **Step 4: Ruční ověření na jednom dopravci:** dočasně spusť s jediným dopravcem (env `PIDT_FLEET_ONLY=1102`, ponechat jako ladicí volbu) → otevře se Safari, vznikne `.vozovy-park-cache/1102-1.html` a CSV s 9 vozy Kokořínského SOK. Druhé spuštění nic nestahuje (z cache). CSV z tohoto testu necommituj.
- [ ] **Step 5: Commit** – `git commit -m "feat(xtask): vozovy-park command downloading fleet via Safari (#18)"`

---

### Task 7: Aplikace: načtení vozového parku a plnění jízdy

**Files:**
- Create: `crates/app/src/fleet_loader.rs`
- Modify: `crates/app/src/state.rs` (`fleet: RwSignal<Option<Arc<Fleet>>>`, `fleet_loaded: RwSignal<bool>`), `crates/app/src/main.rs` nebo místo, kde se volá `timetable_loader::install` (zavolej i `fleet_loader::install`), `crates/app/src/realtime.rs`, `crates/app/src/screens/home.rs`, `crates/app/src/screens/edit.rs`

**Interfaces:**
- Consumes: `Fleet`, `FleetFile` (Task 1); `fill_vehicle_details`, `on_vehicle_changed`, `on_vehicle_changed_keep_plate` (Task 2)
- Produces:
  ```rust
  // fleet_loader.rs
  pub async fn load() -> Option<Arc<Fleet>>;               // GET data/vozovy-park.json; chyba/404 → None
  pub fn install(state: AppState);                         // jako timetable_loader::install: start + retry na popředí/online, jen dokud fleet je None
  pub async fn ready(state: AppState) -> Option<Arc<Fleet>>; // čeká na fleet_loaded (polling 200 ms, max 10 s)
  ```
  Soubor je mimo `.pidt` a `manifest.json`, service worker ho cachuje do `APP_CACHE` (cacheFirst, obnoví se s novým buildem). `sw.js` neměnit. `purge_data_cache_except` se ho netýká.

  Plnění:
  - `realtime::fill_vehicle`: místo `apply_known_plate` → `let fleet = fleet_loader::ready(state).await;` a pak `fill_vehicle_details(&mut current, fleet.as_deref(), all, true)`.
  - `home.rs` (změna čísla): `on_vehicle_changed(&mut r, all, state.fleet.get_untracked().as_deref())`.
  - `edit.rs`: `plate_touched` → `on_vehicle_changed_keep_plate(..)`, jinak `on_vehicle_changed(..)`, obojí s fleetem.

- [ ] **Step 1:** Implementuj (logika je otestovaná v Task 2; tady jen napojení).
- [ ] **Step 2:** `cargo build -p app --target wasm32-unknown-unknown` → OK; `cargo test --workspace --exclude app` → PASS.
- [ ] **Step 3: Commit** – `git commit -m "feat(app): load fleet data and fill vehicle type and plate (#18)"`

---

### Task 8: Aplikace: zobrazení typu, odkaz, zdroj a statistiky

**Files:**
- Modify: `crates/app/src/components.rs` (`RideRow`), `crates/app/src/screens/edit.rs` (`ReadOnly` a formulář pod výbavou), `crates/app/src/screens/home.rs` (pod polem čísla vozu), `crates/app/src/screens/stats.rs`, `crates/app/src/screens/settings.rs`, `crates/app/style.css` (jen pokud je třeba)

**Interfaces:**
- Consumes: `vehicle_info`, `with_fleet_types`, `Fleet::downloaded` (Task 1); `by_vehicle_type`, `VehicleCount.vehicle_type` (Task 3)

Texty (přesně):
- Karta jízdy: `vůz {číslo} · {SPZ} · {typ} ({rok}) {ikony}`. SPZ a rok se vynechají, když chybí: `vůz 9301 · Škoda 15T3 (2014) ♿❄`.
- Detail (čtení i úprava): `Typ: {typ} · výroba {rok}` (bez roku jen `Typ: {typ}`), odkaz `Vůz na seznam-autobusu.cz ↗` (`target="_blank" rel="noopener"`, jen když `site_url` je `Some`), drobně `Data: seznam-autobusu.cz, stav k {d. m. yyyy}`.
- Probíhající jízda: pod číslem vozu drobně `{typ} ({rok})`.
- Statistiky: `CountList title="Typy vozů"` hned za „Dopravci“. V „Nejčastější vozy“ položka `{číslo} · {SPZ} · {typ}` (chybějící části se vynechají). Vstup `compute*` = `with_fleet_types(rs, fleet)`.
- Nastavení (`<dl>` vedle „Verze“): `<dt>"Data o vozech"</dt><dd>"seznam-autobusu.cz, stav k {d. m. yyyy}"</dd>`, jen když je fleet načtený.

- [ ] **Step 1:** Implementuj.
- [ ] **Step 2:** `cargo build -p app --target wasm32-unknown-unknown` → OK.
- [ ] **Step 3: Commit** – `git commit -m "feat(app): show vehicle type, link and data source; type statistics (#18)"`

---

### Task 9: Stažení dat, ověření v aplikaci, dokumentace

**Files:**
- Create: `data/vozovy-park.csv`, `data/vozovy-park.meta.json` (výstup příkazu)
- Modify: `README.md` (sekce o datech: jak a jak často obnovit vozový park a podmínky provozovatele: uvést zdroj, stahovat jako uživatel, nezatěžovat server)

- [ ] **Step 1:** `cargo xtask vozovy-park` (≈ 1 h, Safari v popředí nevadí). Souhrn: všech 34 dopravců z tabulky má >0 vozů. Kontrola CSV: obsahuje řádek `"Dopravní podnik hl. m. Prahy, akciová společnost",9301,Škoda 15T3,2014,`.
- [ ] **Step 2:** `MSYS_NO_PATHCONV=1 cargo xtask dist --public-url / --no-data` a pak ověřit `dist/data/vozovy-park.json` (počet vozů v řádu tisíců, velikost vypsaná).
- [ ] **Step 3: Ruční ověření v prohlížeči / na iPhonu** (`docs/testing-iphone.md`): jízda s vozem DPP 9301 (ručně zadané číslo) ukáže `Škoda 15T3 (2014)`, odkaz vede na detail vozu, ve statistikách jsou „Typy vozů“, v nastavení „Data o vozech“. Ručně zadaná SPZ se po změně čísla v téže úpravě nepřepíše. Stará verze aplikace (předchozí build, zapisuje jen sloupce A:AC) jízdu s vyplněným `vehicle_type` nepoškodí. Ověřit stejně jako u `equipment` v #17.
- [ ] **Step 4: Commit** – `git add data/vozovy-park.csv data/vozovy-park.meta.json README.md && git commit -m "feat(data): fleet data from seznam-autobusu.cz (closes #18)"`
- [ ] **Step 5:** Komentář do #18 se shrnutím a odškrtnutými kritérii, na nástěnce stav „Hotovo“.
