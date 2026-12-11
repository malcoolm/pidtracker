# Vývoj nezávislý na OS (#43) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Vývojové úkoly (dev server, náhled s daty, sestavení) jako příkazy `cargo xtask` běžící stejně na macOS, Linuxu i Windows; CI kontroluje i Windows a macOS; dokumentace bez příkazů vázaných na OS.

**Architecture:** Nové příkazy v `xtask` (clap), statický server jen nad `std::net`; nový workflow s maticí OS; brána nasazení beze změny.

**Tech Stack:** Rust 2024, clap, std::net, GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-11-vyvoj-nezavisly-na-os-design.md`

## Global Constraints

- Žádné nové závislosti v `xtask` (server jen `std`).
- CI volá `cargo xtask dist --public-url /pidtracker/` výslovně – beze změny.
- Commity anglicky s `(#43)`; texty a dokumentace česky; práce na `main`.
- Každý task končí zeleným `cargo xtask check`.

## Review Focus

1. Požadavek s `..` nebo `%2e%2e` mimo `dist/` → 404, žádný soubor mimo `dist/` (test v Task 2).
2. `.wasm` musí mít `Content-Type: application/wasm`, jinak prohlížeč WASM nenačte (test v Task 2).
3. Dotaz s `?query` a koncové `/` → stejný soubor jako bez nich (test v Task 2).
4. Prázdná proměnná `PIDTRACKER_GOOGLE_CLIENT_ID=""` nepřebije soubor `.google-client-id` (test v Task 1).
5. Cesty na Windows: oddělovače `\` v `resolve` nevzniknou z URL (`/a\..\b`) – odmítnout `\` (test v Task 2).

---

### Task 1: Google Client ID a výchozí `--public-url /`

**Files:** Modify `xtask/src/main.rs`, `.gitignore`

**Interfaces:**
- Produces: `fn google_client_id(env: Option<String>, file: Option<String>) -> Option<String>`; `fn client_id_for(root: &Path) -> Option<String>` (čte `PIDTRACKER_GOOGLE_CLIENT_ID` a `root/.google-client-id`); `const CLIENT_ID_FILE: &str = ".google-client-id"`.

- [ ] **Step 1: Test**
```rust
#[test]
fn client_id_from_env_then_file() {
    assert_eq!(google_client_id(Some("env.apps".into()), Some("file.apps\n".into())).as_deref(), Some("env.apps"));
    assert_eq!(google_client_id(Some("  ".into()), Some("file.apps\n# komentář".into())).as_deref(), Some("file.apps"));
    assert_eq!(google_client_id(None, Some("\n".into())), None);
    assert_eq!(google_client_id(None, None), None);
}
```
- [ ] **Step 2:** `cargo test -p xtask client_id` → FAIL.
- [ ] **Step 3:** Implementace; `dist` předá ID trunku přes `.env("PIDTRACKER_GOOGLE_CLIENT_ID", …)` (bez ID vypíše upozornění „přihlášení Googlem nebude fungovat“); `Dist.public_url` výchozí `"/"`; `.gitignore` + `/.google-client-id`.
- [ ] **Step 4:** `cargo test -p xtask` → PASS.
- [ ] **Step 5:** commit `feat(xtask): Google client ID from env or file, default public URL / (#43)`.

### Task 2: `cargo xtask serve` a `cargo xtask preview`

**Files:** Create `xtask/src/preview.rs`; Modify `xtask/src/main.rs` (příkazy `Serve`, `Preview`)

**Interfaces:**
- Consumes: `client_id_for` (Task 1), `dist(public_url, data)`.
- Produces: `pub fn resolve(dist: &Path, url_path: &str) -> Option<PathBuf>`, `pub fn content_type(path: &Path) -> &'static str`, `pub fn serve(dist: &Path, listener: TcpListener) -> Result<()>` (vlákno na spojení), `pub const PREVIEW_ADDR: &str = "127.0.0.1:8090"`.

- [ ] **Step 1: Testy**
```rust
#[test]
fn resolves_inside_dist_only() {
    // dist s index.html, app.wasm, data/manifest.json
    assert_eq!(resolve(&d, "/"), Some(d.join("index.html")));
    assert_eq!(resolve(&d, "/data/manifest.json?v=3"), Some(d.join("data/manifest.json")));
    assert_eq!(resolve(&d, "/../Cargo.toml"), None);
    assert_eq!(resolve(&d, "/%2e%2e/Cargo.toml"), None);
    assert_eq!(resolve(&d, "/a\\..\\index.html"), None);
    assert_eq!(resolve(&d, "/neni.js"), None);
    assert_eq!(resolve(&d, "/data/"), None); // složka bez index.html
}
#[test]
fn content_types() {
    assert_eq!(content_type(Path::new("a.wasm")), "application/wasm");
    assert_eq!(content_type(Path::new("a.js")), "text/javascript; charset=utf-8");
    assert_eq!(content_type(Path::new("index.html")), "text/html; charset=utf-8");
    assert_eq!(content_type(Path::new("m.webmanifest")), "application/manifest+json");
    assert_eq!(content_type(Path::new("t.pidt")), "application/octet-stream");
}
#[test]
fn serves_files_over_http() {
    // TcpListener na 127.0.0.1:0, serve ve vlákně; GET /app.wasm → 200 + application/wasm + tělo;
    // GET /neni → 404; GET /../x → 404
}
```
- [ ] **Step 2:** `cargo test -p xtask preview` → FAIL.
- [ ] **Step 3:** Implementace; odpověď s `Content-Length`, `Cache-Control: no-store`, `Connection: close`; HEAD bez těla; jiné metody 405. `Serve` = `trunk serve` ve `crates/app` s ID (Task 1). `Preview { gtfs, fetch_gtfs, no_data }` = `dist("/", data)` a `serve` na `PREVIEW_ADDR` s výpisem adresy.
- [ ] **Step 4:** `cargo test -p xtask` → PASS; ručně `cargo xtask preview --no-data` + `curl -sI http://127.0.0.1:8090/` → 200 text/html.
- [ ] **Step 5:** commit `feat(xtask): serve and preview commands, no Python needed (#43)`.

### Task 3: CI na Windows a macOS

**Files:** Create `.github/workflows/os-checks.yml`

- [ ] **Step 1:** Workflow „Kontroly na všech OS“: `on: pull_request, schedule (cron "0 6 * * 1"), workflow_dispatch`; `permissions: {}`; job `checks` s `contents: read`, `strategy.fail-fast: false`, `matrix.os: [windows-latest, macos-latest]`; kroky jako `checks.yml` (checkout@v7, `rustup toolchain install`, rust-cache, install-action `cargo-deny@0.22.3`, `cargo xtask check`).
- [ ] **Step 2:** Ověřit YAML (`ruby -ryaml`).
- [ ] **Step 3:** commit `ci: checks on Windows and macOS for pull requests and weekly (#43)`. Skutečný běh po pushi (`gh workflow run`); selže-li `aws-lc-sys` na Windows → `ureq` na `ring` (ruling).

### Task 4: Dokumentace

**Files:** Modify `README.md`, `docs/setup-google.md`, `CLAUDE.md`

- [ ] **Step 1:** README: Prerekvizity podle OS (rustup; Windows: Visual Studio Build Tools „Desktop development with C++“; trunk; cargo-deny 0.22.3), Vývoj jen příkazy `cargo xtask check|serve|preview|dist`, `.google-client-id`, tabulka xtask; `vozovy-park` jen macOS; odstranit PowerShell/Git Bash/Python.
- [ ] **Step 2:** `docs/setup-google.md`: lokálně soubor `.google-client-id` nebo proměnná; `http://localhost:8080` (serve) i `http://127.0.0.1:8090` (preview) jako povolené origins.
- [ ] **Step 3:** CLAUDE.md: řádek o OS bez `MSYS_NO_PATHCONV`; zmínit `cargo xtask serve/preview`.
- [ ] **Step 4:** `cargo xtask check` → PASS; commit `docs: development commands for all platforms (#43)`; #43 zavřít ručně po úspěšném běhu „Kontroly na všech OS“.
