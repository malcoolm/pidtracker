# Nasazuje se jen bezpečný a licenčně čistý kód (epic #30, story #31–#37)

Krátký návrh pro celý epic najednou. Schváleno 10. 12. 2026 („přijímám všechny návrhy“).

## Proč

Nasazovat jen kód bez známých zranitelností v závislostech, licenčně čistý a prošlý kontrolou
kvality. Dnes CI spouští jen testy a build; audit závislostí (#28) se dělal ručně.

## Přístupy

Epic už cestu určil (cargo-deny, brána v CI, denní audit, Dependabot, zafixovaný Rust).
Zvažované varianty: `cargo audit` místo `cargo deny` (jen zranitelnosti, ne licence a původ);
zůstat na `stable` (nová verze clippy občas nečekaně zablokuje nasazení). Zvoleno podle epicu.

## Rozhodnuto

### #31 `deny.toml` a `cargo xtask check`
- `advisories`: RustSec; zranitelnosti, unsound a yanked = chyba. Výjimky jen s komentářem
  a odkazem na issue (unmaintained `chrono`/`chrono-tz` → #29, `paste` přes leptos), pokud je
  `cargo deny` hlásí.
- `licenses`: povolené MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unicode-3.0,
  **BSL-1.0, CC0-1.0, CDLA-Permissive-2.0** (volné licence, které závislosti skutečně používají).
  **MPL-2.0 jen jako výjimka** pro `cssparser`, `cssparser-macros`, `dtoa-short`, `selectors`:
  táhne je `scraper` v nástroji `xtask` (stahování vozového parku), do aplikace se nedostanou.
  Vlastní crate MIT.
- `bans`: wildcard verze zakázané; duplicitní verze jen varování.
- `sources`: jen crates.io, žádné git závislosti.
- `cargo xtask check`: clippy workspace (`--all-targets -D warnings`), clippy `app` pro
  wasm32 (`-D warnings`), `cargo deny check`, testy (`--workspace --exclude app`); skončí chybou,
  když kterákoli kontrola selže.
- `docs/proces.md`: Definition of Done + „prošel `cargo xtask check`“; README: instalace cargo-deny.

### #36 Zafixovaný Rust
- `rust-toolchain.toml`: **1.100.1**, komponenty `clippy`, `rustfmt`, target `wasm32-unknown-unknown`.
- Workflow berou verzi z tohoto souboru (ne `@stable`). Zvedání ručně samostatným commitem;
  v `docs/proces.md` připomínka zkontrolovat novou verzi Rustu na začátku sprintu.

### #33 Pravidla clippy
- `[workspace.lints.rust] unsafe_code = "forbid"`; `[workspace.lints.clippy]` `unwrap_used`,
  `dbg_macro`, `todo`, `unimplemented` = `warn`; každá crate `[lints] workspace = true`.
- `.expect("…")` se zprávou povolené. Testy smějí `unwrap` (povolení pro `cfg(test)`).
- Existující `unwrap` v produkčním kódu nahradit (`expect` s důvodem, `?`, nebo výchozí hodnota),
  chování aplikace se nemění. Skupina `pedantic` se nezapíná.

### #32 Brána v CI
- Job `checks` v `deploy.yml` i `release.yml` (stejné kontroly jako `cargo xtask check`, s `--locked`);
  `build`/`release` má `needs: checks`. Platí i pro plánovaná pondělní nasazení dat.

### #37 Actions
- Oficiální akce na verze pro Node.js 24; akce třetích stran (`dtolnay/rust-toolchain`,
  `Swatinem/rust-cache`, `taiki-e/install-action`) zafixované na SHA s komentářem verze.
- `permissions` na nutné minimum (na úrovni jobů).

### #34 Denní audit a Dependabot
- Workflow „Audit závislostí“: denní cron + `workflow_dispatch`, `cargo deny check advisories`;
  při nálezu založí nebo doplní **jedno** otevřené issue (`chyba`, `k probrání`) se seznamem
  RUSTSEC ID a crate; duplicitní nezakládá.
- `.github/dependabot.yml`: `cargo` a `github-actions`, týdně, seskupené PR.
- Dependabot alerts zapnout v nastavení repozitáře (přes `gh`, po souhlasu uživatele).

### #35 Licence mimo Cargo
- `docs/licence.md`: jízdní řády PID (GTFS), polohy vozů a mimořádnosti (Golemio API),
  vozový park (seznam-autobusu.cz, souhlas provozovatele), font Vánoční hory (`assets/fonts`,
  `crates/app/public/fonts`), ikony aplikace (`crates/app/public/icons*`, `icons-src`).
  U každého zdroj, licence, povinnosti a jak je aplikace plní.
- Aplikace mapové podklady nepoužívá.
- Chybějící uvedení zdroje doplnit do Nastavení → O aplikaci. Asset bez jasné licence nahradit
  nebo k němu založit issue.

## Necháno na implementaci

- Pořadí: #31 → #36 → #33 → #32 + #37 → #34 → #35 (brána v CI až po čistém clippy).
- Přesné verze a SHA akcí, cron čas auditu, text automaticky zakládaného issue.

## Rizika

- Push změn ve `.github/workflows` může vyžadovat token s oprávněním `workflow`.
- Přísná brána může zastavit pondělní nasazení dat při nové zranitelnosti; denní audit ji má
  nahlásit dřív.

## Kritéria přijetí

V issues #31–#37.
