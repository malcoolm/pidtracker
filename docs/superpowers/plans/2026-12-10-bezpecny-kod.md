# Bezpečný a licenčně čistý kód – implementační plán (epic #30)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Nasazení a vydání proběhne jen po čistých kontrolách (clippy, cargo-deny, testy); zranitelnosti hlásí denní audit; licence závislostí, dat a assetů jsou ověřené a zdokumentované.

**Architecture:** Konfigurace v kořeni repa (`deny.toml`, `rust-toolchain.toml`, `clippy.toml`, `[workspace.lints]`), jeden lokální příkaz `cargo xtask check` se stejnými kontrolami jako job `checks` v CI, nový workflow auditu se skriptem pro zakládání issue, dokumentace licencí.

**Tech Stack:** cargo-deny, clippy, GitHub Actions, gh CLI, Rust 1.100.1.

**Spec:** `docs/superpowers/specs/2026-12-10-bezpecny-kod-design.md`

## Global Constraints

- Práce na `main`; commity anglicky s `(#31)`…`(#37)`; poslední commit `closes #31 … #37`, epic #30 se zavře ručně.
- Povolené licence: MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unicode-3.0, BSL-1.0, CC0-1.0, CDLA-Permissive-2.0. MPL-2.0 jen výjimka pro `cssparser`, `cssparser-macros`, `dtoa-short`, `selectors` (přes `scraper` v `xtask`).
- Každá výjimka v `deny.toml` má komentář s důvodem a odkazem na issue.
- Rust **1.100.1** v `rust-toolchain.toml` (clippy, rustfmt, wasm32-unknown-unknown).
- Lints: `unsafe_code = "forbid"`; clippy `unwrap_used`, `dbg_macro`, `todo`, `unimplemented` = `warn`; `.expect("…")` povoleno; testy smějí `unwrap`.
- Kontroly (lokálně i v CI): `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo clippy -p app --target wasm32-unknown-unknown --locked -- -D warnings`; `cargo deny check`; `cargo test --workspace --exclude app --locked`.
- Akce: `actions/checkout` v7, `actions/upload-pages-artifact` v5, `actions/deploy-pages` v5 (Node.js 24); třetí strany na SHA s komentářem verze (`Swatinem/rust-cache` v2.9.3, `taiki-e/install-action` v2.90.19).
- Texty dokumentace a aplikace česky.

## Review Focus

1. Plánované pondělní nasazení dat (cron) projde jobem `checks` stejně jako push – brána se nesmí dát obejít jiným triggerem (`workflow_dispatch`, cron).
2. Denní audit při opakovaném nálezu téže zranitelnosti nezaloží duplicitní issue; při čistém auditu nic nezakládá a neselže kvůli prázdnému výstupu.
3. Release ze staršího tagu (`workflow_dispatch` s `tag`) po přidání brány dál funguje – checks běží nad kódem tagu, ne `main`.
4. Náhrada `unwrap` v produkčním kódu nezmění chování (žádný nový pád ani tichá změna výsledku).
5. Lokální `cargo xtask check` a CI kontrolují totéž; selhání kterékoli kontroly ukončí příkaz nenulovým kódem.

---

### Task 1: `deny.toml` a `cargo xtask check` (#31)

**Files:**
- Create: `deny.toml`
- Modify: `xtask/src/main.rs` (subcommand `Check`), `docs/proces.md` (Definition of Done), `README.md` (instalace cargo-deny, `cargo xtask check`)

**Interfaces:**
- Produces: `fn check_steps() -> Vec<Vec<&'static str>>` v `xtask/src/main.rs` – argumenty `cargo` pro čtyři kontroly v pořadí z Global Constraints (bez `--locked` lokálně je v pořádku, ale pořadí a příznaky `-D warnings` stejné); `cargo xtask check` je spustí postupně a skončí chybou s názvem selhané kontroly.

- [ ] **Step 1: Test v `xtask/src/main.rs`**

```rust
#[test]
fn check_runs_clippy_both_targets_deny_and_tests() {
    let steps: Vec<String> = check_steps().iter().map(|s| s.join(" ")).collect();
    assert!(steps[0].starts_with("clippy --workspace --all-targets") && steps[0].ends_with("-D warnings"));
    assert!(steps[1].contains("-p app --target wasm32-unknown-unknown") && steps[1].ends_with("-D warnings"));
    assert_eq!(steps[2], "deny check");
    assert!(steps[3].starts_with("test --workspace --exclude app"));
    assert_eq!(steps.len(), 4);
}
```

- [ ] **Step 2:** `cargo test -p xtask check_runs` → FAIL (funkce neexistuje).
- [ ] **Step 3:** Implementovat `check_steps` a subcommand `Check` (`cargo` s argumenty, `status.success()` jinak `bail!("kontrola selhala: cargo …")`).
- [ ] **Step 4:** `cargo test -p xtask` → PASS.
- [ ] **Step 5:** Napsat `deny.toml` podle specu (`[graph] all-features = true`, `[advisories]`, `[licenses] allow = […]` + `exceptions` pro MPL-2.0, `[bans] wildcards = "deny"`, `multiple-versions = "warn"`, `[sources] unknown-registry = "deny"`, `unknown-git = "deny"`). Výjimky `advisories.ignore` přidat jen pro ID, která `cargo deny check` skutečně hlásí.
- [ ] **Step 6:** `cargo deny check` → `advisories ok, bans ok, licenses ok, sources ok`.
- [ ] **Step 7: Negativní ověření (vrátit po ověření).** a) Do `xtask/Cargo.toml` dočasně přidat crate s GPL-3.0 (např. `gpl-3-license-example` nebo jiný z crates.io s GPL-3.0) → `cargo deny check licenses` selže. b) `cargo update -p serde_json --precise 1.0.154` → `cargo deny check advisories` selže s RUSTSEC-2026-0650. Obojí vrátit (`git checkout Cargo.toml Cargo.lock xtask/Cargo.toml`).
- [ ] **Step 8:** `docs/proces.md` Definition of Done: řádek „prošel `cargo xtask check`“. README: `cargo install cargo-deny --locked` a `cargo xtask check`.
- [ ] **Step 9:** Commit `build: cargo-deny config and cargo xtask check (#31)`.

### Task 2: Zafixovaný Rust (#36)

**Files:**
- Create: `rust-toolchain.toml`
- Modify: `docs/proces.md` (sekce Konec/začátek sprintu: připomínka zkontrolovat novou verzi Rustu)

- [ ] **Step 1:** `rust-toolchain.toml`: `channel = "1.100.1"`, `components = ["clippy", "rustfmt"]`, `targets = ["wasm32-unknown-unknown"]`.
- [ ] **Step 2:** `rustup show active-toolchain` → `1.100.1-…` (overridden by rust-toolchain.toml); `cargo xtask check` → PASS kromě případných nálezů pro Task 3 (zatím bez lints, takže PASS).
- [ ] **Step 3:** Připomínka v `docs/proces.md` (začátek sprintu: zkontrolovat novou stabilní verzi Rustu, zvednout samostatným commitem `build: Rust 1.x.y`).
- [ ] **Step 4:** Commit `build: pin Rust 1.100.1 in rust-toolchain.toml (#36)`.

### Task 3: Společná pravidla clippy (#33)

**Files:**
- Modify: `Cargo.toml` (`[workspace.lints.rust]`, `[workspace.lints.clippy]`), `crates/*/Cargo.toml` a `xtask/Cargo.toml` (`[lints] workspace = true`)
- Create: `clippy.toml` (`allow-unwrap-in-tests = true`, `allow-dbg-in-tests = true`)
- Modify: soubory s `unwrap` v produkčním kódu (dnes cca `gtfs-prep/src/lib.rs`, `pid-core/src/{time,sheet,stats}.rs`, `pid-core/src/timetable/router.rs`, `xtask/src/main.rs`, části `app`), `examples/*.rs` a `gtfs-prep/tests/*.rs` (`#![allow(clippy::unwrap_used)]` s komentářem „příklad/test: pád je v pořádku“)

- [ ] **Step 1:** Zapnout lints a `clippy.toml`.
- [ ] **Step 2:** Obě clippy kontroly s `-D warnings` → FAIL se seznamem `unwrap_used` (to je „červená“ tohoto úkolu – zapsat počet nálezů).
- [ ] **Step 3:** Každý nález v produkčním kódu nahradit bez změny chování: invariant → `.expect("<proč nemůže selhat>")`; chyba, kterou funkce umí vrátit → `?`; jinak stejná výchozí hodnota, jakou kód fakticky předpokládal. Příklady a integrační testy povolit na úrovni souboru.
- [ ] **Step 4:** Ověřit `unsafe_code = "forbid"`: dočasně přidat `unsafe {}` do `pid-core/src/lib.rs` → `cargo build -p pid-core` selže; vrátit.
- [ ] **Step 5:** `cargo xtask check` → PASS (obě clippy bez varování, deny ok, testy ok).
- [ ] **Step 6:** Commit `build: workspace lints forbid unsafe and warn on unwrap, dbg, todo (#33)`.

### Task 4: Brána v CI a akce pro Node.js 24 (#32, #37)

**Files:**
- Modify: `.github/workflows/deploy.yml`, `.github/workflows/release.yml`

- [ ] **Step 1:** Nový job `checks` v obou workflow (první v pořadí): checkout (v release s `ref: refs/tags/${{ env.TAG }}`), `rustup toolchain install` (verze z `rust-toolchain.toml`; akce `dtolnay/rust-toolchain` se odstraní), `Swatinem/rust-cache@<SHA> # v2.9.3`, `taiki-e/install-action@<SHA> # v2.90.19` s `tool: cargo-deny`, pak čtyři kontroly z Global Constraints s `--locked`.
- [ ] **Step 2:** `build` (deploy) a `release` (release) mají `needs: checks`; z buildu zmizí krok Tests (běží v checks).
- [ ] **Step 3:** Akce: `actions/checkout@v7`, `actions/upload-pages-artifact@v5`, `actions/deploy-pages@v5`; třetí strany na SHA získaný `gh api repos/<owner>/<repo>/git/ref/tags/<tag>` (u anotovaného tagu dereferencovat na commit) s komentářem verze.
- [ ] **Step 4:** `permissions` na úrovni jobů: `checks` a `build` jen `contents: read`; `deploy` `pages: write`, `id-token: write`; `release` `contents: write`. Na úrovni workflow `permissions: {}`.
- [ ] **Step 5:** YAML ověřit: `python3 -c 'import yaml,sys;[yaml.safe_load(open(f)) for f in sys.argv[1:]]' .github/workflows/*.yml` → bez chyby; pokud je k dispozici `actionlint`, i ten.
- [ ] **Step 6:** Commit `ci: checks gate deploy and release; actions on Node.js 24 pinned to SHA (#32, #37)`. Skutečné ověření (selhání na varování clippy, běh bez upozornění na Node.js 20) až po pushi.

### Task 5: Denní audit a Dependabot (#34)

**Files:**
- Create: `.github/workflows/audit.yml`, `.github/scripts/audit-issue.sh`, `.github/dependabot.yml`

**Interfaces:**
- Produces: `audit-issue.sh <deny-json-file>`: z JSON výstupu `cargo deny --format json check advisories` vytáhne dvojice (RUSTSEC ID, crate); prázdné → nic. Jinak najde otevřené issue s názvem „Zranitelnosti v závislostech (denní audit)“; když neexistuje, založí ho se štítky `chyba`, `k probrání` a seznamem; když existuje, přidá komentář jen s ID, která v něm ještě nejsou. Proměnná `DRY_RUN=1` jen vypíše, co by udělal.

- [ ] **Step 1: Test skriptu** – fixture `.github/scripts/fixtures/deny-advisory.json` (vygenerovat z `cargo deny --format json check advisories` nad `serde_json` 1.0.154 jako v Task 1, pak Cargo.lock vrátit) a prázdný výstup; `DRY_RUN=1 .github/scripts/audit-issue.sh fixtures/deny-advisory.json` vypíše „založit issue … RUSTSEC-2026-0650 serde_json“; nad prázdným výstupem vypíše „bez nálezů“ a skončí 0.
- [ ] **Step 2:** Spustit před implementací → FAIL (skript neexistuje).
- [ ] **Step 3:** Implementovat skript (bash + `jq` + `gh`).
- [ ] **Step 4:** Test ze Step 1 → PASS.
- [ ] **Step 5:** `audit.yml`: `schedule` denně 05:00 UTC + `workflow_dispatch`; `permissions: contents: read, issues: write`; checkout, `rustup toolchain install`, install cargo-deny (SHA jako v Task 4), `cargo deny --format json check advisories 2> deny.json || true`, `.github/scripts/audit-issue.sh deny.json` s `GH_TOKEN`.
- [ ] **Step 6:** `dependabot.yml`: `version: 2`; `cargo` a `github-actions` v `/`, `schedule.interval: weekly`, `groups` se vzorem `"*"`, `open-pull-requests-limit: 1`.
- [ ] **Step 7:** YAML ověřit jako v Task 4.
- [ ] **Step 8:** Commit `ci: daily dependency audit opens k probrání issue; Dependabot (#34)`.
- [ ] **Step 9 (po souhlasu uživatele):** zapnout Dependabot alerts: `gh api -X PUT repos/malcoolm/pidtracker/vulnerability-alerts`.

### Task 6: Licence dat, map a assetů (#35)

**Files:**
- Create: `docs/licence.md`
- Modify: `crates/app/src/screens/settings.rs` (O aplikaci: zdroje dat), `docs/testing-iphone.md` (kontrolní bod AB), `README.md` (odkaz na `docs/licence.md`)

- [ ] **Step 1:** Ověřit licence z primárních zdrojů (web): PID otevřená data (GTFS jízdních řádů), Golemio API (polohy vozů, mimořádnosti), seznam-autobusu.cz (souhlas – z #18), fonty Fira Sans a Vánoční hory (`OFL.txt`, `LICENSE-vanocni-hory.txt`), ikony aplikace (vlastní tvorba? ověřit v historii `git log -- crates/app/public/icons* crates/app/icons-src`).
- [ ] **Step 2:** `docs/licence.md`: tabulka zdroj | licence | povinnosti | jak je plníme; závislosti odkázat na `deny.toml`.
- [ ] **Step 3:** Nastavení → O aplikaci: řádky „Jízdní řády a polohy vozů: PID / Golemio (licence …)“ a „Písma: Fira Sans, Vánoční hory (SIL OFL 1.1)“ podle toho, co licence vyžadují; stávající „Data o vozech“ zůstává.
- [ ] **Step 4:** Asset bez jasné licence → založit issue (`k probrání`) a zapsat do `docs/licence.md`.
- [ ] **Step 5:** `cargo xtask check` → PASS; build `app` pro wasm32.
- [ ] **Step 6:** Kontrolní bod AB v `docs/testing-iphone.md` (zdroje dat v Nastavení).
- [ ] **Step 7:** Commit `docs: licences of data, fonts and icons; attribution in settings (closes #31, closes #32, closes #33, closes #34, closes #35, closes #36, closes #37)`.
