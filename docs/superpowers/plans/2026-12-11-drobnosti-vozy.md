# Drobnosti po typu vozu a ručním typu (#40) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Vozový park vybírá z duplicitních čísel správný vůz (stav, pak rok), parser čte celé číslo, a drobnosti z #18/#38 jsou opravené.

**Architecture:** Pravidlo předvolby žije v `pid_core::fleet` (sdílí ho aplikace i `xtask`). `xtask` stahuje navíc stav vozu a zapisuje bezpečně; aplikace jen používá nové funkce a opravuje drobnosti v UI.

**Tech Stack:** Rust 2024, Leptos 0.8 (CSR), scraper, csv, serde.

**Spec:** `docs/superpowers/specs/2026-12-11-drobnosti-vozy-design.md`

## Global Constraints

- Komunikace a texty česky; commity anglicky, conventional commits s `(#40)`, poslední `(closes #40)`.
- Práce přímo na `main`, bez větví.
- Kód stavu „provozní“ = `zar` (CSS třída `original-state-zar`).
- Starý CSV i JSON bez stavu se musí dál načíst (`#[serde(default)]`).
- Každý task končí zeleným `cargo xtask check`.

## Review Focus

1. Číslo z feedu bez přípony („3031“) musí najít vůz, jehož číslo na webu je „3031 III“ → test v Task 1 (přípona v `<sup>` i za mezerou).
2. Dvě jízdy téhož čísla u různých dopravců s různým typem → offline převzetí nedá nic, ne náhodný typ → test v Task 4.
3. Vozový park bez stavu (starý JSON v cache telefonu) → předvolba podle roku, nic nespadne → test v Task 2.
4. Kandidáti se stejným stavem i rokem → žádný vůz (ne první v pořadí) → test v Task 2.
5. Běh `vozovy-park` jen z cache → „stav k“ je datum nejstarší stránky, ne dnešek → test v Task 3.

---

### Task 1: Parser – celé číslo a stav vozu

**Files:**
- Modify: `xtask/src/fleet/parse.rs` (`ScrapedVehicle`, `number_digits` → `vehicle_number`, `parse_page`)
- Create: `xtask/tests/fixtures/vozovy-park/arriva-253-p4.html` (kopie `.vozovy-park-cache/253-4.html`)

**Interfaces:**
- Produces: `ScrapedVehicle { …, pub state: String }` (kód stavu, např. `"zar"`, `"muz"`; prázdný, když třída chybí).

- [ ] **Step 1: Testy**

```rust
#[test]
fn keeps_full_number_with_hyphen() {
    let p = parse_page(ARRIVA, 4);
    assert!(p.vehicles.iter().any(|v| v.number == "71-1101" && v.plate == "2TE 1601"));
    assert!(!p.vehicles.iter().any(|v| v.number == "71"));
}

#[test]
fn reads_vehicle_state() {
    let p = parse_page(DPP, 1);
    assert_eq!(p.vehicles.iter().find(|v| v.number == "109").unwrap().state, "muz");
    assert!(p.vehicles.iter().filter(|v| v.state == "zar").count() > 0);
}

#[test]
fn strips_roman_suffix_after_space() {
    assert_eq!(strip_roman("3031 III"), "3031");
    assert_eq!(strip_roman("71-1101"), "71-1101");
    assert_eq!(strip_roman("12E"), "12E");
}
```
Stávající `takes_bold_number_and_strips_roman_suffix` (`<sup>`) musí dál projít.

- [ ] **Step 2:** `cargo test -p xtask parse` → FAIL (chybí `ARRIVA`, `state`, `strip_roman`).
- [ ] **Step 3:** `fn strip_roman(s: &str) -> String` (odstraní koncové „ <I|V|X…>“), `fn vehicle_number(el: ElementRef) -> String` = vlastní text prvku bez `<sup>`, `trim`, pak `strip_roman`. Stav z tokenu třídy řádku `original-state-<kód>`.
- [ ] **Step 4:** `cargo test -p xtask` → PASS.
- [ ] **Step 5:** commit `fix(fleet): parse full vehicle number and vehicle state (#40)`.

### Task 2: Předvolba vozu v `pid_core::fleet`

**Files:**
- Modify: `crates/pid-core/src/fleet.rs`

**Interfaces:**
- Produces:
  - `FleetVehicle { …, #[serde(default)] pub state: String }`
  - `pub const STATE_IN_SERVICE: &str = "zar";`
  - `pub fn preferred(candidates: &[&FleetVehicle]) -> Option<usize>` – index do `candidates`.
  - `Fleet::ambiguous(&self) -> Vec<(String, String)>` – (dopravce z GTFS, číslo), seřazené.

- [ ] **Step 1: Testy** (pomocná `veh(number, type, year, state)` k existující `fleet()` v testech)

```rust
#[test]
fn prefers_in_service_then_newest() {
    // DPP 3031: provozní SOR 2025 před Karosou 1994 v dílnách; i když je Karosa novější, vyhrává provozní.
    let a = veh("3031", "Karosa C 734", Some(2026), "dilny");
    let b = veh("3031", "SOR NS 12 electric", Some(2025), "zar");
    assert_eq!(preferred(&[&a, &b]), Some(1));
    // Oba provozní: autobus 2011 před metrem 1989.
    let bus = veh("3674", "SOR NB 12", Some(2011), "zar");
    let metro = veh("3674", "81-71M", Some(1989), "zar");
    assert_eq!(preferred(&[&metro, &bus]), Some(1));
}

#[test]
fn tie_gives_nothing() {
    let a = veh("05", "Iveco Crossway", Some(2017), "zar");
    let b = veh("05", "Iveco Crossway", Some(2017), "zar");
    assert_eq!(preferred(&[&a, &b]), None);
}

#[test]
fn without_state_falls_back_to_year() {
    let a = veh("109", "Ringhoffer", Some(1901), "");
    let b = veh("109", "SOR TNS 18", Some(2022), "");
    assert_eq!(preferred(&[&a, &b]), Some(1));
}

#[test]
fn find_uses_preferred_and_lists_ambiguous() {
    // fleet() se dvěma vozy 109 (historický/provozní) a dvěma 05 (shoda) u téhož dopravce
    let f = /* Fleet::new(FleetFile{…}) */;
    assert_eq!(f.find("DP", "109").unwrap().vehicle.vehicle_type, "SOR TNS 18");
    assert!(f.find("DP", "05").is_none());
    assert_eq!(f.ambiguous(), vec![("DP".to_string(), "05".to_string())]);
}
```
Plus deserializace JSONu vozu bez `state` → `state == ""`.

- [ ] **Step 2:** `cargo test -p pid-core fleet` → FAIL.
- [ ] **Step 3:** `preferred`: klíč (stav == `zar`, rok); jediné maximum → jeho index, jinak `None`. `Fleet::new`: `exact` = `HashMap<(String,String), Option<usize>>` přes `preferred` nad kandidáty dvojice; `by_number` beze změny (jen jediný vůz). `ambiguous` = dvojice s `None`.
- [ ] **Step 4:** `cargo test -p pid-core` → PASS.
- [ ] **Step 5:** commit `fix(fleet): prefer vehicle in service, then newest, for duplicate numbers (#40)`.

### Task 3: `xtask vozovy-park` – stav v CSV, nejednoznačná čísla, datum, bezpečný zápis, přednačtení

**Files:**
- Modify: `xtask/src/fleet/data.rs` (`FleetRow`, `build_rows`, `to_fleet_file`), `xtask/src/fleet/mod.rs` (`run`), `xtask/src/main.rs` (`precache_list`)
- Regenerate: `data/vozovy-park.csv`, `data/vozovy-park.meta.json` (z cache)

**Interfaces:**
- Consumes: `ScrapedVehicle::state` (Task 1), `FleetVehicle::state`, `Fleet::ambiguous` (Task 2).
- Produces: `FleetRow { …, #[serde(rename = "stav", default)] pub state: String }` (poslední sloupec CSV); `pub fn downloaded_date(oldest_page: Option<SystemTime>, now: SystemTime) -> String`; `pub fn write_atomic(path: &Path, contents: &str) -> Result<()>`.

- [ ] **Step 1: Testy**

```rust
#[test]
fn csv_without_state_column_still_reads() {
    let rows = read_csv("dopravce,cislo,typ,rok,spz\nDP,109,SOR TNS 18,2022,\n").unwrap();
    assert_eq!(rows[0].state, "");
}
#[test]
fn state_goes_to_csv_and_app_file() { /* build_rows z page(…) se state "muz" → řádek i FleetVehicle mají "muz"; write_csv má hlavičku …,spz,stav */ }
#[test]
fn downloaded_date_is_oldest_cached_page() {
    // now = 2026-12-11 08:00 UTC, nejstarší stránka 2026-12-10 13:21 UTC → "2026-12-10"; None → "2026-12-11"
}
#[test]
fn write_atomic_replaces_file_and_leaves_no_temp() { /* temp dir; zapsat dvakrát; obsah = druhý; žádný *.tmp */ }
#[test]
fn precache_includes_fleet_json() { /* rozšířit precache_list_covers_app_shell_only: data/vozovy-park.json ano, jiné data/ ne */ }
```

- [ ] **Step 2:** `cargo test -p xtask` → FAIL.
- [ ] **Step 3:** Implementace; v `run` sbírat `modified()` použitých stránek z cache (čerstvě stažená = žádný záznam), datum přes `downloaded_date` v `pid_core::time::TZ`; CSV a meta přes `write_atomic` (dočasný soubor vedle cíle + `rename`); po zápisu vypsat `Fleet::new(to_fleet_file(…)).ambiguous()` jako „nejednoznačná čísla (aplikace nevybere vůz): …“.
- [ ] **Step 4:** `cargo test -p xtask` → PASS; `cargo xtask vozovy-park` (jen cache) → vypíše 6 nejednoznačných čísel (ARRIVA autobusy 01, 02, 05; ARRIVA STŘEDNÍ ČECHY 9822; ARRIVA CITY 8851; Vega Tour 246), CSV má sloupec `stav`, „stav k 2026-12-10“. Pokud počet nesedí, zapsat zjištění do ledgeru (ruling), nepřizpůsobovat data.
- [ ] **Step 5:** commit `feat(fleet): vehicle state in fleet data, report ambiguous numbers, safe writes, precache (#40)` včetně přegenerovaných dat.

### Task 4: Převzetí z dřívějších jízd podle dopravce

**Files:**
- Modify: `crates/pid-core/src/ride.rs` (`known_plate`, `known_type`, `fill_vehicle_details`), `crates/pid-core/src/stats.rs` (`VehicleCount`, seskupení), `crates/app/src/screens/stats.rs` (jen pokud se změní pole)

**Interfaces:**
- Produces: `known_plate(rides: &[Ride], operator: &str, vehicle: &str) -> Option<String>`, `known_type(rides: &[Ride], operator: &str, vehicle: &str) -> Option<String>`; `VehicleCount { pub operator: String, … }`.

- [ ] **Step 1: Testy**

```rust
#[test]
fn known_type_prefers_same_operator() {
    // 8758 u DPP „Tatra T3“ (starší), 8758 u ARRIVA „SOR NB 12“ (novější) → pro DPP "Tatra T3"
}
#[test]
fn known_type_other_operator_only_when_unanimous() {
    // jízdy 8758 jen u jiných dopravců: shodný typ → ten typ; dva různé typy → None
}
#[test]
fn top_vehicles_grouped_by_operator_and_number() {
    // 8758 DPP ×2, 8758 ARRIVA ×1 → dva řádky, každý se svým typem
}
```
Stávající testy `known_plate_*` upravit na novou signaturu (dopravce ze `sample_ride`).

- [ ] **Step 2:** `cargo test -p pid-core` → FAIL.
- [ ] **Step 3:** Implementace: stejný dopravce → nejnovější; jinak množina hodnot ze všech nesmazaných jízd čísla – jediná hodnota → ta, jinak `None`.
- [ ] **Step 4:** `cargo xtask check` → PASS.
- [ ] **Step 5:** commit `fix(rides): take type and plate from earlier rides of the same operator (#40)`.

### Task 5: Aplikace – úprava jízdy, trim, sezónní vzhled

**Files:**
- Modify: `crates/app/src/screens/edit.rs`, `crates/app/src/components.rs` (`VehicleTypeInfo`, karta jízdy), `crates/app/src/realtime.rs`, `crates/app/src/app.rs`, `docs/testing-iphone.md`

**Interfaces:**
- Consumes: `pid_core::fleet::vehicle_info` beze změny.
- Produces: `VehicleTypeInfo(ride: Ride, #[prop(optional)] typed: Option<Signal<String>>)`.

UI crate nemá testy (wasm); ověření = `cargo xtask check` (clippy wasm32) + kontrolní bod na iPhonu.

- [ ] **Step 1: Předvyplnění po načtení.** `type_prefill` jako `RwSignal<String>`, příznak `type_touched` nastaví `on:input`; `Effect` na `state.fleet`: když není `type_touched`, přepočítá předvolbu a nastaví `type_prefill` i `vtype`. `apply_typed_type` dostane aktuální `type_prefill`.
- [ ] **Step 2: Řádek „Typ: …“.** V úpravě `VehicleTypeInfo typed=vtype.into()`: neprázdný psaný typ odlišný od `info.vehicle_type` → „Typ: {psaný}“ bez roku, odkaz a zdroj zůstávají.
- [ ] **Step 3: Trim.** `ride.vehicle.trim().is_empty()` v `components.rs` (karta), `edit.rs` (detail „Vůz:“), `realtime.rs` (oba výskyty); zobrazené číslo `trim()`.
- [ ] **Step 4: Sezónní vzhled jednou.** Místo `Effect::new` `Effect::watch(move || state.seasonal_look.get(), move |on, _, _| season.set(apply_season(*on)), false)`.
- [ ] **Step 5:** `docs/testing-iphone.md`: kontrolní bod AC – #40 (DPP 109 / 3031 ukáže provozní vůz; úprava jízdy otevřená hned po startu se předvyplní; psaný typ v řádku „Typ:“; číslo z mezer = bez čísla; offline první start po aktualizaci ukáže typy).
- [ ] **Step 6:** `cargo xtask check` → „všechny kontroly prošly“; commit `fix(app): late fleet prefill, typed type line, trimmed vehicle number, single season apply (closes #40)`.
