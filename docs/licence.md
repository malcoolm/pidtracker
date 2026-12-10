# Licence dat, písem a ikon

Co aplikace přebírá mimo Cargo, pod jakou licencí a jak plní povinnosti (#35). Licence
závislostí Rustu hlídá `cargo deny check` podle [`deny.toml`](../deny.toml) (#31). Vlastní kód
je pod licencí MIT ([`LICENSE`](../LICENSE)).

Stav ověřen 10. 12. 2026.

## Data

| Zdroj | Co | Licence | Povinnosti | Jak je plníme |
|---|---|---|---|---|
| PID / ROPID – otevřená data ([pid.cz/o-systemu/opendata](https://pid.cz/o-systemu/opendata/)) | jízdní řády GTFS (`data.pid.cz/PID_GTFS.zip`), zpracované do `.pidt` | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/legalcode.cs): „je nutné uvést autora a případné provedené změny“; data „preview“ bez záruky | uvést autora (PID / ROPID) a že data jsou upravená | Nastavení → O aplikaci: „Jízdní řády: PID (ROPID), CC BY 4.0, upraveno pro aplikaci“ |
| Golemio API ([api.golemio.cz](https://api.golemio.cz/pid/docs/openapi/)) | polohy vozů, zpoždění a mimořádnosti (GTFS-RT `vehicle_positions.pb`, `trip_updates.pb`, `alerts.pb`) | dokumentace je značí jako **Open Data** („opendata-available“), výslovnou licenci neuvádí; data publikuje ROPID | uvádět zdroj („Zdroj dat: Golemio“, jak to dělá golemio.cz); licenci potvrdit u provozovatele | Nastavení → O aplikaci: „Polohy vozů a mimořádnosti: Golemio (Operátor ICT) a PID“; potvrzení licence: issue [#39](https://github.com/malcoolm/pidtracker/issues/39) |
| seznam-autobusu.cz | typ, rok výroby a SPZ vozů (`data/vozovy-park.csv`) | bez veřejné licence; **souhlas provozovatele** (#18): uvést zdroj, stahovat jako uživatel, nezatěžovat server | uvést zdroj | detail jízdy (odkaz na vůz, „Data: seznam-autobusu.cz, stav k …“) a Nastavení → O aplikaci; stahování pomalé (30 s na stránku, `cargo xtask vozovy-park`) |

Mapové podklady aplikace nepoužívá.

## Písma

| Soubor | Licence | Povinnosti | Jak je plníme |
|---|---|---|---|
| Fira Sans (`crates/app/public/fonts/fira-sans-*.woff2`) | SIL Open Font License 1.1 | přiložit licenci, písmo neprodávat samostatně | `crates/app/public/fonts/OFL.txt` se nasazuje s aplikací |
| Vánoční hory (`assets/fonts/vanocni-hory/`, `crates/app/public/fonts/vanocni-hory-700.woff2`) – upravené Mountains of Christmas (Font Diner, Inc DBA Tart Workshop) | Apache License 2.0 | přiložit licenci, označit změny, nepoužít původní název | `LICENSE.txt` / `LICENSE-vanocni-hory.txt`, změny popsané v `assets/fonts/vanocni-hory/README.md`, vlastní název „Vanocni Hory“ |

## Ikony a obrázky

| Soubor | Původ | Licence |
|---|---|---|
| `crates/app/public/icons/` (písmeno P s pruhem) | vlastní tvorba v projektu (commit ccbd41e) | MIT jako kód |
| `crates/app/public/icons-halloween/` | vlastní tvorba v projektu (commit 536ab8d) | MIT jako kód |
| `crates/app/public/icons-vanoce/`, `crates/app/icons-src/vanoce.svg` | vlastní tvorba v projektu (#7) | MIT jako kód |
| `crates/app/src/illustrations/*.svg` | vlastní tvorba v projektu (#5) | MIT jako kód |

## Při přidání nového zdroje

Nová data, písmo nebo obrázek se zapíše sem (zdroj, licence, povinnosti, jak je plníme).
Bez jasné licence se nepoužije, nebo se k němu založí issue `k probrání`.
