# Vývoj nezávislý na OS (#43) – krátký návrh

## Proč

Vývoj se přesunul z Windows na macOS a nemá být vázaný na jeden OS. Dnes: README má příkazy jen pro
PowerShell / Git Bash, náhled s daty potřebuje Python, `--public-url /` se píše ručně (Git Bash ho
poškodí) a CI kontroluje jen Linux.

## Cíle

1. `cargo xtask serve` – `trunk serve` ve `crates/app` (port 8080 z `Trunk.toml`) s Google Client ID.
   Bez dat jízdního řádu a vozového parku (ty přidává až `dist`).
2. `cargo xtask preview [--gtfs <cesta> | --fetch-gtfs | --no-data]` – `dist` s `--public-url /` a pak
   statický server v xtasku na `127.0.0.1:8090` (jen `std`, bez nových závislostí): GET/HEAD,
   `/` → `index.html`, cesty mimo `dist/` (`..`) odmítnuté (404), správné `Content-Type`
   (`application/wasm` nutné pro načtení WASM), neznámý soubor 404.
3. `cargo xtask dist` – výchozí `--public-url /`; CI předává `/pidtracker/` výslovně (beze změny).
4. Google Client ID: `PIDTRACKER_GOOGLE_CLIENT_ID` (neprázdná), jinak první řádek souboru
   `.google-client-id` v kořeni repa (v `.gitignore`), jinak bez přihlášení s upozorněním.
   Platí pro `dist`, `serve` i `preview`.
5. CI: nový workflow „Kontroly na všech OS“ – `windows-latest` a `macos-latest`, kroky jako
   `cargo xtask check`; spouští se u pull requestů, jednou týdně a ručně. Brána nasazení zůstává
   na Linuxu (`checks.yml`). Selže-li `aws-lc-rs` na Windows, přepnout `ureq` v `gtfs-prep` na `ring`.
6. Dokumentace: README (požadavky podle OS, jednotné příkazy), `docs/setup-google.md`,
   CLAUDE.md; `cargo xtask vozovy-park` jen macOS (Safari), data jsou v repu.

## Nečíle

- Skripty `.github/scripts/*.sh` – běží jen v CI na Linuxu.
- `vozovy-park` na jiném OS než macOS (ochrana webu vyžaduje skutečný prohlížeč Safari).

## Přístupy

- **A: příkazy `cargo xtask` (zvoleno uživatelem)** – jedna implementace v Rustu pro všechny OS.
- B: `scripts/*.sh` + `*.ps1` – duplicita, rozcházení verzí, povolení skriptů na Windows.
- C: `just`/`make` – další nástroj, na Windows hůř dostupný.
