# Základní vzhled, výbava během jízdy a ruční typ vozu – implementační plán

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Přepínač sezónního vzhledu v Nastavení (#25), ikony výbavy u probíhající jízdy (#27) a ruční typ vozu v úpravě jízdy (#38).

**Architecture:** Logika se dá do `pid-core`, kde jde testovat: výběr sezóny (`season.rs`), text řádku vozu a zobrazení typu (`fleet.rs`), pravidla ručního typu (`ride.rs`). Aplikace (`crates/app`) jen napojí signály, localStorage a formuláře.

**Tech Stack:** Rust 2024, Leptos 0.8 CSR (WASM), chrono.

**Spec:** `docs/superpowers/specs/2026-12-10-vzhled-vybava-typ-design.md`

## Global Constraints

- Práce přímo na `main`; commity anglicky, conventional commits s `(#25)`, `(#27)`, `(#38)`; poslední commit uzavírá všechny tři.
- Texty aplikace česky, přesně: sekce „Vzhled“, zaškrtávátko „Sezónní vzhled (Vánoce, Halloween)“, pole „Typ vozu“.
- Přepínač: výchozí zapnuto, uložený jen v localStorage pod klíčem `pt.seasonal_look`, do tabulky ne.
- Ikona aplikace se nemění; `?vanoce=1` / `?halloween=1` vynutí sezónu i při vypnutém přepínači.
- Ikony výbavy = `Equipment::icons()` (jen kladné údaje, jako karta v historii).
- Ruční typ se ukládá do existujícího `Ride.vehicle_type` (sloupec AD), žádný nový sloupec.
- Ověření: `cargo test -p pid-core`, `cargo clippy -p app --target wasm32-unknown-unknown`, `cargo build -p app --target wasm32-unknown-unknown`.

## Review Focus

1. Uživatel v úpravě přepíše typ a zároveň změní číslo vozu nebo dopravce → zůstane jeho typ, ne typ nového vozu z vozového parku.
2. Uložení úpravy bez sáhnutí na předvyplněný typ (předvyplněný z vozového parku) → do jízdy se nic nezapíše, `vehicle_type` zůstane prázdný.
3. Feed doplní číslo vozu jízdě, u které už je ručně zadaný typ → typ se nepřepíše.
4. Přepínač vypnutý, aplikace se vrátí do popředí (přepočet sezóny v `on_visible`) → sezónní vzhled se nevrátí.
5. Výbava dorazí z feedu až během jízdy → ikony se na obrazovce probíhající jízdy objeví bez obnovení.

---

### Task 1: Přepínač sezónního vzhledu (#25)

**Files:**
- Modify: `crates/pid-core/src/season.rs` (nová funkce + testy)
- Modify: `crates/app/src/util.rs` (klíč), `crates/app/src/state.rs` (signál), `crates/app/src/season.rs` (`current_season`, `apply_season`), `crates/app/src/app.rs:34-40`, `crates/app/src/screens/settings.rs`

**Interfaces:**
- Produces: `pid_core::season::effective_season(forced: Option<Season>, enabled: bool, today: NaiveDate) -> Option<Season>`; `AppState.seasonal_look: RwSignal<bool>`, `AppState::set_seasonal_look(&self, on: bool)`; `apply_season(enabled: bool) -> Option<Season>` v `crates/app/src/season.rs`.

- [ ] **Step 1: Testy v `pid-core/src/season.rs`**

```rust
#[test]
fn effective_season_respects_switch_and_forcing() {
    let xmas = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
    let plain = NaiveDate::from_ymd_opt(2026, 6, 1).unwrap();
    assert_eq!(effective_season(None, true, xmas), Some(Season::Vanoce));
    assert_eq!(effective_season(None, false, xmas), None);
    assert_eq!(effective_season(Some(Season::Halloween), false, plain), Some(Season::Halloween));
    assert_eq!(effective_season(Some(Season::Vanoce), true, plain), Some(Season::Vanoce));
    assert_eq!(effective_season(None, true, plain), None);
}
```

- [ ] **Step 2:** `cargo test -p pid-core effective_season` → FAIL (funkce neexistuje).
- [ ] **Step 3:** Implementovat `effective_season`: vynucená sezóna má přednost, jinak `season(today)` jen při `enabled`.
- [ ] **Step 4:** `cargo test -p pid-core` → PASS.
- [ ] **Step 5: Aplikace.**
  - `keys::SEASONAL_LOOK = "pt.seasonal_look"`; `seasonal_look` v `AppState` načtený `ls_get::<bool>(…).unwrap_or(true)`; `set_seasonal_look` uloží a nastaví signál (vzor `set_planner_buffer`).
  - `current_season(enabled: bool)` čte z URL jen vynucenou sezónu a volá `effective_season`; `apply_season(enabled)` ji předá dál.
  - `app.rs`: `apply_season(state.seasonal_look.get_untracked())` při startu i v `on_visible`; navíc `Effect` sledující `state.seasonal_look`, který nastaví `season.set(apply_season(on))` (vzhled se změní hned).
  - Nastavení: sekce `<h3>"Vzhled"</h3>` před „Vyhledávání spojení“ s `<label><input type="checkbox" prop:checked=… on:change=…/>"Sezónní vzhled (Vánoce, Halloween)"</label>`.
- [ ] **Step 6:** clippy a build pro wasm32 (Global Constraints) → bez chyb a varování.
- [ ] **Step 7:** Commit `feat(app): switch back to basic PID look in season (#25)`.

### Task 2: Výbava u probíhající jízdy (#27)

**Files:**
- Modify: `crates/pid-core/src/fleet.rs` (funkce + testy), `crates/app/src/screens/home.rs:144-151`

**Interfaces:**
- Consumes: `VehicleInfo::short_label()`, `Equipment::from_tokens(&str).icons()`.
- Produces: `pid_core::fleet::running_label(info: Option<&VehicleInfo>, equipment: &str) -> Option<String>`.

- [ ] **Step 1: Testy v `fleet.rs`**

```rust
#[test]
fn running_label_joins_type_and_icons() {
    let info = VehicleInfo { vehicle_type: "Škoda 15T3".into(), year: Some(2014), site_url: None };
    assert_eq!(running_label(Some(&info), "wheelchair,ac,usb").as_deref(), Some("Škoda 15T3 (2014) · ♿❄🔌"));
    assert_eq!(running_label(None, "wheelchair,no-ac").as_deref(), Some("♿"));
    assert_eq!(running_label(Some(&info), "").as_deref(), Some("Škoda 15T3 (2014)"));
    assert_eq!(running_label(None, "no-ac"), None);
}
```

(Tokeny ověř proti `Equipment::from_tokens`; pokud se jmenují jinak, uprav vstup testu, ne očekávaný výstup.)

- [ ] **Step 2:** `cargo test -p pid-core running_label` → FAIL.
- [ ] **Step 3:** Implementovat: části `[short_label, icons]` bez prázdných, spojit `" · "`, prázdné → `None`.
- [ ] **Step 4:** `cargo test -p pid-core` → PASS.
- [ ] **Step 5:** `home.rs`: řádek pod „Číslo vozu“ volá `running_label(vehicle_info(&r, fleet).as_ref(), &r.equipment)` uvnitř stávající reaktivní closure (čte `state.ride(&id)`, takže se obnoví po uložení výbavy z feedu).
- [ ] **Step 6:** clippy a build pro wasm32 → bez chyb.
- [ ] **Step 7:** Commit `feat(app): show vehicle equipment while riding (#27)`.

### Task 3: Pravidla ručního typu v pid-core (#38)

**Files:**
- Modify: `crates/pid-core/src/ride.rs` (2 funkce + testy), `crates/pid-core/src/fleet.rs` (`vehicle_info` + test)

**Interfaces:**
- Produces:
  - `pid_core::ride::apply_typed_type(ride: &mut Ride, prefill: &str, input: &str) -> bool`: když se `input.trim()` liší od `prefill.trim()`, uloží `input.trim()` do `vehicle_type` a vrátí `true`; jinak nic nemění a vrátí `false`. Volá se až po změně vozu/dopravce.
  - `pid_core::ride::fill_from_feed(ride: &mut Ride, fleet: Option<&Fleet>, all: &[Ride])`: jako `fill_vehicle_details(…, true)`, ale neprázdný `vehicle_type` ponechá.
  - `vehicle_info` vrátí pro jízdu bez čísla vozu `Some(VehicleInfo { vehicle_type, year: None, site_url: None })`, když má uložený typ; bez typu `None` jako dosud.

- [ ] **Step 1: Testy v `ride.rs` (modul `typed_type_tests`, vozový park jako v `change_vehicle_tests`: DPP 8775 = „SOR NB 12“)**

```rust
#[test] fn untouched_prefill_is_not_stored() {
    let mut r = ride("DPP", "8775", ""); // vehicle_type prázdný, prefill z vozového parku
    assert!(!apply_typed_type(&mut r, "SOR NB 12", " SOR NB 12 "));
    assert_eq!(r.vehicle_type, "");
}
#[test] fn typed_type_survives_vehicle_change_in_same_edit() {
    let mut r = ride("DPP", "9999", "");
    change_vehicle(&mut r, "8775", false, &[], Some(&fleet()));
    assert!(apply_typed_type(&mut r, "", "Škoda 15T"));
    assert_eq!(r.vehicle_type, "Škoda 15T");
}
#[test] fn cleared_type_falls_back_to_fleet() {
    let mut r = ride("DPP", "8775", "");
    r.vehicle_type = "Ruční".into();
    assert!(apply_typed_type(&mut r, "Ruční", ""));
    assert_eq!(r.vehicle_type, "");
    assert_eq!(crate::fleet::vehicle_info(&r, Some(&fleet())).unwrap().vehicle_type, "SOR NB 12");
}
#[test] fn feed_fill_keeps_manual_type() {
    let mut r = ride("DPP", "8775", "");
    r.vehicle_type = "Ruční".into();
    fill_from_feed(&mut r, Some(&fleet()), &[]);
    assert_eq!((r.vehicle_type.as_str(), r.license_plate.as_str()), ("Ruční", "1AB 1111"));
}
#[test] fn feed_fill_sets_empty_type() {
    let mut r = ride("DPP", "8775", "");
    fill_from_feed(&mut r, Some(&fleet()), &[]);
    assert_eq!(r.vehicle_type, "SOR NB 12");
}
```

V `fleet.rs`: `vehicle_info_shows_stored_type_without_number` (vůz `""`, typ „Tatra T3“ → `Some`, `site_url == None`) a beze typu → `None`.

- [ ] **Step 2:** `cargo test -p pid-core typed_type vehicle_info` → FAIL.
- [ ] **Step 3:** Implementovat tři změny podle Interfaces.
- [ ] **Step 4:** `cargo test -p pid-core` → PASS (včetně stávajících testů `vehicle_info`).
- [ ] **Step 5:** Commit `feat(core): manual vehicle type rules (#38)`.

### Task 4: Pole „Typ vozu“ v úpravě jízdy (#38)

**Files:**
- Modify: `crates/app/src/screens/edit.rs`, `crates/app/src/realtime.rs:50`, `crates/app/src/components.rs:116-137`

**Interfaces:**
- Consumes: `apply_typed_type`, `fill_from_feed`, `vehicle_info` (Task 3).

- [ ] **Step 1:** `edit.rs`: `prefill = vehicle_info(&ride, state.fleet.get_untracked().as_deref()).map(|i| i.vehicle_type).unwrap_or_default()`; signál `vtype` s touto hodnotou; pole `<label>"Typ vozu" <input type="text" …/></label>` hned za „Číslo vozu“ (před `VehicleTypeInfo` a „SPZ“).
- [ ] **Step 2:** Při uložení po bloku změny vozu/dopravce zavolat `apply_typed_type(&mut r, &prefill, &vtype.get_untracked())`.
- [ ] **Step 3:** `realtime.rs`: místo `fill_vehicle_details(…, true)` volat `fill_from_feed`.
- [ ] **Step 4:** `components.rs` (`RideRow`): text vozu i pro jízdu bez čísla, má-li uložený typ (pak bez čísla a SPZ jen typ a ikony); s číslem beze změny.
- [ ] **Step 5:** clippy a build pro wasm32 → bez chyb; `cargo test -p pid-core` → PASS.
- [ ] **Step 6:** Commit `feat(app): manual vehicle type in ride edit (#38)`.

### Task 5: Kontrolní body a uzavření

**Files:**
- Modify: `docs/testing-iphone.md` (kontrolní body Y, Z, AA)

- [ ] **Step 1:** Přidat body podle kritérií přijetí v #25 (Y – přepínač vzhledu), #27 (Z – výbava během jízdy), #38 (AA – ruční typ vozu): každé kritérium jako jeden řádek `- [ ]` s konkrétním krokem na iPhonu.
- [ ] **Step 2:** `cargo test --workspace --exclude app` a build pro wasm32 → PASS.
- [ ] **Step 3:** Commit `docs: iPhone checkpoints for look switch, equipment and manual type (closes #25, closes #27, closes #38)`. Push jen po souhlasu uživatele, kontrola na iPhonu po nasazení.
