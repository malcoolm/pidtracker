# Výběr vozu, když číslu odpovídá víc vozů (#48) – plán implementace

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Předvolba vozu podle druhu jízdy, nabídka „Který vůz?“ v úpravě jízdy a rok a odkaz
vybraného vozu všude, kde se vůz ukazuje.

**Architecture:** Logika je v `pid_core::fleet`: předvolba s druhem jízdy, kandidáti pro nabídku
a určení vozu jízdy podle typu a SPZ. Aplikace (`crates/app`, Leptos) jen kreslí nabídku a výběr
zapíše do polí Typ vozu a SPZ. Vozový park dostane ID vozu z webu (`xtask`) kvůli přímému odkazu.

**Tech Stack:** Rust (edition jako repo), Leptos (WASM), `cargo xtask check`, `cargo xtask e2e` (Safari).

**Spec:** `docs/superpowers/specs/2026-12-11-vyber-vozu-design.md`

## Global Constraints

- Texty aplikace i komentáře česky; commity anglicky, conventional commits, `(#48)`, poslední
  `(closes #48)`; práce na `main`.
- Před každým commitem `cargo xtask check` zelený. Varování `cargo deny` o duplicitních verzích
  se neskrývají.
- Žádný nový sloupec v Google tabulce (`sheet.rs` beze změny).
- Starý `vozovy-park.csv` / JSON bez nových polí se musí dál načíst (`#[serde(default)]`).
- Druh jízdy z dat: `Ride::kind()` (`RouteKind`), ve formuláři úpravy signál `kind: Option<u16>`
  → `RouteKind::from_gtfs`, `None` → `RouteKind::Other`.
- Pasování k druhu: `Bus` ↔ vůz s neprázdnou SPZ; `Tram`, `Trolleybus`, `Metro` ↔ vůz bez SPZ;
  ostatní druhy pravidlo nepoužijí.
- Pořadí předvolby: (pasuje k druhu, provozní `zar`, rok) sestupně; shoda na prvním místě = žádný.
- Popisky stavů (legenda webu): `zar` provozní, `dilny` v dílnách/v opravě, `doco` dočasně
  odstaven, `ods` dlouhodobě odstaven, `defod` definitivně odstaven, `muz` historický/muzejní,
  `sluz` služební, `nzr` dosud nezařazen do provozu, `zap` zapůjčen jinému dopravci, `prod`
  prodán/předán jinému dopravci, `zrus` vyřazen, `vrak` vyřazen (existuje vrak), `srot`
  sešrotován, `nez` neznámý; jiný kód beze změny, prázdný kód = bez popisku.
- Odkaz: s ID `https://seznam-autobusu.cz/vuz/{id}`, bez ID dnešní
  `https://seznam-autobusu.cz/seznam?prov=1&iddopravce={site_id}&ciselnaRada={číslo}`.

## Review Focus

1. Výběr historického vozu bez SPZ a současná změna čísla v téže úpravě: uloží se prázdná SPZ,
   ne SPZ předvoleného vozu (test v Task 4, e2e).
2. Ručně zadaná SPZ s jinými mezerami/velikostí písmen („7ac3380“) musí vůz určit stejně jako
   „7AC 3380“ (test v Task 2).
3. Starší jízda s typem, který žádnému vozu neodpovídá: typ bez roku, odkaz předvoleného vozu,
   jako v #40 (test v Task 2).
4. Jízda s neznámým druhem (`route_type` `None`): chování jako v #40, nic nepadá (test v Task 2).
5. Nabídka nesmí blikat/přepisovat pole, když se vozový park načte až po otevření úpravy
   (e2e v Task 4 otevírá úpravu po načtení; ruční kontrola při review).

---

### Task 1: ID vozu z webu ve vozovém parku

**Files:**
- Modify: `crates/pid-core/src/fleet.rs` (`FleetVehicle`, `site_url`, testy)
- Modify: `xtask/src/fleet/data.rs` (`FleetRow`, `build_rows`, `to_fleet_file`, testy)
- Modify: `crates/pid-core/src/ride.rs` (testovací konstruktory `FleetVehicle`, ř. ~585, ~693)
- Modify: `data/vozovy-park.csv` (přegenerovat)

**Interfaces:**
- Produces: `FleetVehicle.car_id: Option<u32>` (`#[serde(default)]`);
  `pub fn vehicle_url(op: &FleetOperator, v: &FleetVehicle) -> String` nahrazuje `site_url`
  (ta zůstane jen jako soukromá pomocná pro odkaz bez ID, nebo se zruší);
  `FleetRow.car_id: Option<u32>`, CSV sloupec `id` na konci (`#[serde(rename = "id", default)]`).

- [ ] **Step 1: Failing testy**
  - `fleet.rs`: `vehicle_url_uses_car_id` – vůz s `car_id: Some(85346)` u DPP (site 106) →
    `"https://seznam-autobusu.cz/vuz/85346"`; s `None` → `"…/seznam?prov=1&iddopravce=106&ciselnaRada=9301"`.
  - `fleet.rs`: `vehicle_without_car_id_deserializes` – JSON bez `car_id` → `None`.
  - `data.rs`: v `csv_roundtrip_and_sorting` hlavička `"dopravce,cislo,typ,rok,spz,stav,id\n"`
    a první řádek Kokořína má `car_id: Some(<data-car-id z fixture>)`; nový test
    `csv_without_id_column_reads` – CSV s hlavičkou `dopravce,cislo,typ,rok,spz,stav` → `car_id: None`.
- [ ] **Step 2:** `cargo test -p pid-core fleet && cargo test -p xtask fleet` → FAIL (chybí pole).
- [ ] **Step 3:** Přidat pole, plnit z `ScrapedVehicle.car_id` (`parse::<u32>().ok()`), předat
  v `to_fleet_file`; `vehicle_info` použije `vehicle_url`.
- [ ] **Step 4:** Testy → PASS.
- [ ] **Step 5: Přegenerovat data ze stažených stránek** (cache platí do 17. 12., Safari se nespustí):
  `cargo xtask vozovy-park`. Očekávané: žádné „stahuji …“, „zapsáno data/vozovy-park.csv (5385 vozů,
  stav k 2026-12-10)“. `head -2 data/vozovy-park.csv` má sloupec `id` s číslem. Pokud by začal
  stahovat (cache prošlá), přerušit Ctrl+C a zeptat se uživatele.
- [ ] **Step 6:** `cargo xtask check` → OK. Commit
  `feat(fleet): vehicle id from seznam-autobusu.cz for direct vehicle link (#48)`.

### Task 2: Předvolba podle druhu jízdy a určení vozu jízdy

**Files:**
- Modify: `crates/pid-core/src/fleet.rs`
- Modify: `crates/pid-core/src/ride.rs` (`fill_vehicle_details` předá `ride.kind()`)

**Interfaces:**
- Consumes: `FleetVehicle.car_id`, `vehicle_url` (Task 1), `RouteKind` (`crate::ride`).
- Produces:
  - `pub fn preferred(candidates: &[&FleetVehicle], kind: RouteKind) -> Option<usize>`
  - `Fleet::find(&self, operator: &str, number: &str, kind: RouteKind) -> Option<FoundVehicle<'_>>`
  - `Fleet::candidates(&self, operator: &str, number: &str) -> Vec<FoundVehicle<'_>>`
    (vozy dvojice dopravce + číslo, bez záložního hledání podle čísla; prázdné, když nic)
  - `Fleet::for_ride(&self, ride: &Ride) -> Option<FoundVehicle<'_>>` – určení vozu jízdy
  - `pub fn same_plate(a: &str, b: &str) -> bool` – bez mezer, bez ohledu na velikost
  - `Fleet::ambiguous()` beze změny signatury (počítá s `RouteKind::Other`)
  - `FoundVehicle` dostane `#[derive(Clone, Copy)]`

Mapa `exact` drží `Vec<usize>` (všechny vozy dvojice), předvolba se počítá při hledání.

`for_ride` (algoritmus, který testy jinak neurčí):
```
kandidáti = candidates(operator, vehicle)
když jízda má typ: shodné = kandidáti s typem == ride.vehicle_type (trim)
  1 shodný → ten; víc → ten s same_plate(ride.license_plate); jinak dál
find(operator, vehicle, ride.kind())
```
`vehicle_info` použije `for_ride`; pravidlo „rok jen k typu nalezeného vozu“ z #40 zůstává.
`with_fleet_types` použije `find(..., r.kind())`.

- [ ] **Step 1: Failing testy** (`fleet.rs`, upravit existující volání `preferred`/`find` na nové
  signatury s `RouteKind::Other`, kde jde o chování z #40):
  - `bus_ride_prefers_vehicle_with_plate`: DPP 4117 – Iveco Streetway 12M (2024, `1AD K300`, `dilny`)
    a Siemens M1A.1 (1998, bez SPZ, `zar`); `preferred(.., Bus)` → Iveco; `preferred(.., Other)` → Siemens.
  - `tram_ride_prefers_vehicle_without_plate`: DPP 6892 – SOR NB 18 (2014, `4AK 7166`, `zar`)
    a ČKD Tatra T3 (1973, bez SPZ, `dilny`); `Tram` → Tatra, `Bus` → SOR.
  - `same_kind_falls_back_to_state_and_year`: DPP 109 Ringhoffer (1901, `muz`) vs SOR TNS 18
    (2022, `zar`), oba bez SPZ, `Trolleybus` → SOR.
  - `for_ride_identifies_by_type_then_plate`: ARRIVA 04 – Iveco Crossway LE CITY 12M 2017
    `1TI 3954` a 2022 `2TE 2104`; jízda s typem „Iveco Crossway LE CITY 12M“ a SPZ `"2te2104"` →
    rok 2022; bez SPZ → předvolba (2022, novější); `same_plate("7ac3380", "7AC 3380")` true.
  - `for_ride_picks_historic_vehicle`: DPP 5002 – SOR NB 18 (2018, `7AC 3380`, `zar`), Tatra T1
    (1952, bez SPZ, `muz`); autobusová jízda s typem „Tatra T1“ → `vehicle_info` rok 1952 a odkaz
    s ID Tatry.
  - `unknown_kind_behaves_like_before`: jízda s `route_type: None` u 4117 → Siemens (jako #40).
  - `stored_type_of_other_vehicle_gets_no_year` (existující) dál prochází.
  - `candidates_lists_exact_group_only`: `candidates(DPP, "8775")` → 1, `candidates("ČSAD Benešov s.r.o.", "7488")` → prázdné.
- [ ] **Step 2:** `cargo test -p pid-core` → FAIL.
- [ ] **Step 3:** Implementovat podle Interfaces; `fill_vehicle_details` volá
  `f.find(&ride.operator, &ride.vehicle, ride.kind())`.
- [ ] **Step 4:** `cargo test -p pid-core` → PASS (včetně testů v `ride.rs`).
- [ ] **Step 5:** `cargo xtask check` → OK. Commit
  `feat(fleet): prefer vehicle matching ride kind, identify ride vehicle by type and plate (#48)`.

### Task 3: Nabídka „Který vůz?“ v jádru

**Files:**
- Modify: `crates/pid-core/src/fleet.rs`

**Interfaces:**
- Consumes: `candidates`, `preferred`, `same_plate` (Task 2).
- Produces:
  - `pub fn state_label(code: &str) -> &str` (tabulka z Global Constraints)
  - `pub struct VehicleChoice { pub vehicle_type: String, pub plate: String, pub label: String, pub selected: bool }`
  - `Fleet::choices(&self, operator: &str, number: &str, kind: RouteKind, typed_type: &str, typed_plate: &str) -> Vec<VehicleChoice>`
    – prázdné, když kandidátů < 2; seřazené podle klíče předvolby sestupně (stabilně);
    `selected` = vůz určený typem a SPZ stejně jako `for_ride`, jinak předvolený, jinak žádný.

Popisek: `"{typ} ({rok})"` (bez roku jen typ), ` · {SPZ}` jen když se typ ve skupině opakuje
a SPZ není prázdná, ` · {state_label}` když stav není prázdný.

- [ ] **Step 1: Failing testy:**
  - `choices_order_and_labels`: DPP 5002, `Bus` → `["SOR NB 18 (2018) · provozní", "Tatra T1 (1952) · historický/muzejní"]`, vybraný první.
  - `choices_show_plate_for_repeated_type`: ARRIVA 04 → popisky obsahují `· 2TE 2104 ·` a `· 1TI 3954 ·`.
  - `choices_select_typed_vehicle`: 5002 s `typed_type = "Tatra T1"`, `typed_plate = ""` → vybraná Tatra.
  - `choices_empty_for_single_vehicle`: 9301 → prázdné.
  - `state_label_known_and_unknown`: `"doco"` → `"dočasně odstaven"`, `"xyz"` → `"xyz"`.
- [ ] **Step 2:** `cargo test -p pid-core fleet` → FAIL.
- [ ] **Step 3:** Implementovat.
- [ ] **Step 4:** → PASS. `cargo xtask check` → OK. Commit `feat(fleet): vehicle choices for ambiguous numbers (#48)`.

### Task 4: Nabídka v úpravě jízdy a e2e

**Files:**
- Modify: `crates/app/src/screens/edit.rs`
- Modify: `xtask/src/e2e/seed.rs`, `xtask/src/e2e/scenarios.rs`
- Modify: `docs/testing-iphone.md` (kontrolní bod pro #48, pokud tam vozové body jsou)

**Interfaces:**
- Consumes: `Fleet::choices`, `VehicleChoice` (Task 3).

Chování:
- Pod `<label>"Číslo vozu"` reaktivně `<label>"Který vůz?" <select>…</select></label>`, jen když
  `choices(operator, vehicle, kind, vtype, plate)` není prázdné (signály formuláře + `state.fleet`).
- Změna výběru: `vtype.set(typ)`, `type_touched.set(true)`, `plate.set(spz)` a
  `chosen: RwSignal<Option<(String, String)>>` = (typ, spz).
- Uložení: po `change_vehicle` / `fill_vehicle_details` a `apply_typed_type` platí, když
  `chosen` je `Some`: `r.vehicle_type = typ; r.license_plate = spz` (výběr má přednost, i prázdná SPZ).

- [ ] **Step 1: e2e scénáře** (seed: autobusové jízdy `route_type` 3 u DPP s čísly 5002 a 4117,
  bez typu; v `seed.rs` vedle `vehicle_rides`, komentář jako u 8002 – po obnově dat ověřit, že
  5002 = SOR NB 18 `zar` + Tatra T1 `muz` a 4117 = Iveco Streetway 12M + Siemens M1A.1):
  - `vyber_vozu_historicky`: otevřít jízdu 5002, v nabídce „Který vůz?“ vybrat volbu začínající
    „Tatra T1“ (nastavit `select.value` a vyslat `change` s `bubbles: true`), uložit; řádek
    obsahuje „Tatra T1 (1952)“ a neobsahuje „7AC 3380“; detail má odkaz s `/vuz/`.
  - `vyber_vozu_zmena_cisla`: jízda 4117, přepsat číslo na 5002, vybrat Tatru, uložit → řádek
    bez „7AC 3380“, s „Tatra T1“.
  - `predvolba_podle_druhu`: autobusová jízda 4117 ukazuje „Iveco Streetway 12M“, ne „Siemens“.
  Zapsat do `scenarios::all()`.
- [ ] **Step 2:** `cargo xtask e2e` → nové scénáře FAIL (nabídka chybí), ostatní PASS.
- [ ] **Step 3:** Implementovat nabídku v `edit.rs`.
- [ ] **Step 4:** `cargo xtask e2e` → vše PASS; `cargo xtask check` → OK.
- [ ] **Step 5:** Commit `feat(app): choose vehicle when its number matches several vehicles (closes #48)`.
