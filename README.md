# PID Tracker

Osobní PWA pro cestování pražskou integrovanou dopravou (PID) a evidenci jízd. Běží offline
nad jízdním řádem PID, živá data bere z PID GTFS-Realtime.

- **Vyhledávání spojení** (domovská obrazovka): odjezd v / příjezd do, z aktuální polohy
  nebo ze zastávky, s pěšími přestupy; nastavitelná rezerva na první nástup a vyloučené
  druhy dopravy. Detail spojení s časovou osou, zpožděním a stavem „stihnu / nestihnu“.
- **Odjezdy ze zastávky** podle polohy, se zpožděním v reálném čase. Vyhledávání zastávek
  bez diakritiky, řazené podle vzdálenosti.
- **Detail spoje**: celá trasa s časy a aktuální polohou vozu.
- **Mimořádnosti PID**: seznam, upozornění v aplikaci, značky na trase.
- **Evidence jízd**: nástup, linka a výstup předvyplněné z polohy a jízdního řádu, číslo
  vozu z živých dat, SPZ, dopravce a poznámka. Jízdy se ukládají offline a synchronizují
  do sdílené Google tabulky.
- **Historie a statistiky** po osobách (i společně „Oba“), obdobích, dopravcích a vozech.
- Vzhled v barvách PID, sezónní motivy (Halloween, Vánoce se sněhem a vánoční ikonou), automatická aktualizace aplikace.

Dokumentace:

- Návrh: [`docs/superpowers/specs/`](docs/superpowers/specs/) (původní návrh
  [`2026-10-25-pidtracker-design.md`](docs/superpowers/specs/2026-10-25-pidtracker-design.md),
  vyhledávání spojení [`2026-11-15-vyhledavani-spojeni-design.md`](docs/superpowers/specs/2026-11-15-vyhledavani-spojeni-design.md))
- Jak řídíme vývoj (hlášení, backlog, sprinty): [`docs/proces.md`](docs/proces.md)
- Licence dat, písem a ikon: [`docs/licence.md`](docs/licence.md)
- Formát jízdního řádu `.pidt`: [`docs/pidt-format.md`](docs/pidt-format.md)
- Verze a poznámky k vydání: [GitHub Releases](https://github.com/malcoolm/pidtracker/releases)
- Nastavení Google: [`docs/setup-google.md`](docs/setup-google.md)
- Nastavení GitHub Pages: [`docs/setup-github-pages.md`](docs/setup-github-pages.md)
- Testování na iPhonu: [`docs/testing-iphone.md`](docs/testing-iphone.md)

## Struktura

| Crate | Účel |
|---|---|
| `crates/pid-core` | Čistá logika s testy: formát a dotazy jízdního řádu, vyhledávání spojení (RAPTOR), GTFS-Realtime (zpoždění, poloha vozů, mimořádnosti), model jízdy, řádky tabulky, slučování synchronizace, statistiky |
| `crates/gtfs-prep` | CLI/knihovna: PID GTFS → kompaktní `timetable-<verze>.pidt` (~1,3 MB, formát PIDT3 s pěšími přestupy) + `manifest.json` |
| `crates/app` | Leptos (CSR) PWA kompilovaná do WebAssembly; service worker `public/sw.js` |
| `xtask` | Vývojové příkazy pro všechny OS: `check` – kontroly před commitem; `serve` – vývojový server; `preview` – sestavení s daty a lokální server; `dist` – složka `dist/` pro GitHub Pages; `e2e` – automatické testy v Safari (jen macOS); `perf` – hlídání rychlosti (jen macOS); `vozovy-park` – stáhne vozový park (jen macOS, viz Data) |

## Prerekvizity

Vývoj funguje stejně na macOS, Linuxu i Windows (#43); všechny vývojové úkoly jsou příkazy
`cargo xtask`, bez shellových skriptů.

1. **Rust** přes [rustup](https://rustup.rs). Verzi i cíl `wasm32-unknown-unknown` si cargo vezme
   z `rust-toolchain.toml` samo.
   - **Windows:** navíc *Visual Studio Build Tools* s volbou „Desktop development with C++“
     (rustup na ni při instalaci upozorní).
   - **macOS:** Xcode Command Line Tools (`xcode-select --install`), pokud ještě nejsou.
2. Nástroje (jednou):

```
cargo install trunk --locked
cargo install cargo-deny --version 0.22.3 --locked   # stejná verze jako v CI
```

3. **Google Client ID** pro přihlášení (viz [`docs/setup-google.md`](docs/setup-google.md)):
   zapište ho do souboru `.google-client-id` v kořeni repa (je v `.gitignore`), nebo nastavte
   proměnnou `PIDTRACKER_GOOGLE_CLIENT_ID`. Bez něj aplikace běží, jen bez přihlášení Googlem.

## Vývoj

```
cargo xtask check                    # všechny kontroly před commitem: clippy (i wasm32), cargo deny, testy
cargo xtask serve                    # vývojový server http://localhost:8080, obnoví se po uložení
cargo xtask preview --fetch-gtfs     # sestavení s daty + server http://127.0.0.1:8090
cargo xtask dist --fetch-gtfs        # jen sestavení do dist/ (výchozí --public-url /)
cargo test --workspace --exclude app # jen testy (vše kromě UI)
```

- `serve` sestavuje jen aplikaci: odjezdy a vyhledávání spojení jsou bez jízdního řádu a typy
  vozů se neukážou. Pro práci s daty použijte `preview` (`--gtfs .gtfs/feed` použije už stažené
  GTFS, `--no-data` sestaví bez jízdního řádu).
- `serve` i `preview` zapisují do stejné složky `dist/`; po `serve` spusťte `preview` znovu.
- Windows, Git Bash: výchozí `--public-url /` funguje, ale ručně zadanou cestu začínající `/`
  (např. `--public-url /pidtracker/`) Git Bash přepíše na cestu Windows – před příkaz dejte
  `MSYS_NO_PATHCONV=1`, nebo použijte PowerShell či cmd.
- Kontroly běží i v CI: brána nasazení na Linuxu, workflow „Kontroly na všech OS“ na Windows
  a macOS (u pull requestů, každé pondělí a ručně).

### Automatické testy v Safari (jen macOS)

`cargo xtask e2e` sestaví aplikaci, spustí ji na lokálním serveru a ve skutečném Safari projde
automatizovatelné kontrolní body (#50): návrat do Historie po úpravě, typ vozu, statistiky,
přepínač sezónního vzhledu a O aplikaci. Jízdy si připraví sám v úložišti prohlížeče, takže
nepotřebuje přihlášení a Google tabulky se nedotkne.

```
safaridriver --enable              # jednou (nebo Safari → Vývojář → Povolit vzdálenou automatizaci)
cargo xtask e2e                    # rychle, bez jízdního řádu (kilometry se přeskočí)
cargo xtask e2e --fetch-gtfs       # včetně kilometrů (--gtfs .gtfs/feed použije stažené GTFS)
```

- Přehled je v `target/e2e/<čas>/report.md` spolu se snímky vizuálních bodů (Vánoce,
  Halloween, štítek linky), které jsou v přehledu označené 📷 „k posouzení“. Snímky posoudí
  Claude, když ho o to požádáte.
- Stejně jako `preview` přepisuje složku `dist/`.
- Ctrl+C běh přeruší a ukončí i `safaridriver`.
- Safari smí najednou ovládat jen jeden program. Když běží jiný (třeba Claude přes Safari),
  `e2e` to ohlásí a stačí ho zavřít.

### Hlídání rychlosti (jen macOS)

Pojistka, aby se aplikace časem nezpomalovala (#51). `cargo xtask perf` sestaví aplikaci
s jízdním řádem a v Safari změří spuštění, načtení jízdního řádu, vyhledání spojení
(Malovanka → Národní třída), odjezdy z Malovanky a Historii a Statistiky s 500 jízdami.

```
cargo xtask perf --fetch-gtfs      # nebo --gtfs .gtfs/feed
```

- Každá operace se změří 5× (po jednom zahřívacím kole) a do `perf/vysledky.csv` se připíše
  medián. Soubor commitujte spolu se změnami, ať je vidět vývoj mezi buildy.
- Porovnává se s posledním měřením ze stejného modelu Macu (v souboru je model, ne jméno
  počítače). Zpomalení o víc než 20 % a zároveň aspoň o 50 ms se vypíše jako varování (⚠).
  Jiný jízdní řád se jen poznamená.
- Čísla z Macu ukazují trend mezi buildy, ne rychlost na telefonu.
- Co sloupce zahrnují: `spusteni_ms` je čas od otevření stránky po připravený jízdní řád;
  `jizdni_rad_ms` stažení, dekódování a sestavení indexu; `spojeni_ms` a `odjezdy_ms` čistý
  výpočet; `historie_ms` a `statistiky_ms` čas od klepnutí v menu po vykreslení (včetně
  přepnutí na Vše, resp. Celkem). Odjezdy trvají kolem 1 ms, jde hlavně o šum.
- Měří se obvykle před commitem, takže sestavení ve sloupci `build` končí na `-dirty`
  (hash je předchozí commit). To je v pořádku.

Kontrola dat jízdního řádu:

```
cargo run -p gtfs-prep --release -- --fetch --out target/data --probe "Náměstí Míru"
```

## Nasazení

GitHub Actions (`.github/workflows/deploy.yml`) při push do `main`, každé pondělí
(PID GTFS platí jen 14 dní) a ručně: testy → `cargo xtask dist --fetch-gtfs` → GitHub Pages.
Aplikace si novou verzi stáhne sama (autoupdate na bezpečné obrazovce).

### Vydání verze

Po zvýšení `version` v `Cargo.toml` a pushi do `main` označte verzi anotovaným tagem;
zpráva tagu bez prvního řádku (např. „PID Tracker 0.7.0“) se stane poznámkami k vydání:

```
git tag -a v0.7.0 -F poznamky.md
git push origin v0.7.0
```

Workflow `.github/workflows/release.yml` vytvoří GitHub Release a přiloží
`pidtracker-v0.7.0.zip` (obsah `dist/` pro cestu `/pidtracker/`). Jízdní řády v zipu
jsou z data sestavení. K tagu, jehož commit workflow ještě neobsahuje, se build dodá
ručně: `gh workflow run release.yml -f tag=v0.5.0`.

## Data

- Jízdní řády: PID open data (<https://pid.cz/o-systemu/opendata/>), soubor
  `https://data.pid.cz/PID_GTFS.zip`, předpočítané do formátu `.pidt` ([`docs/pidt-format.md`](docs/pidt-format.md)).
- Jízdy: Google tabulka uživatele, list `rides` (jeden řádek = jedna jízda, smazané mají
  `deleted = TRUE`) a `people` (e-mail, přezdívka).
- Číslo vozu: veřejný GTFS-Realtime feed poloh vozidel PID (`pid_core::realtime`), jen tramvaje/autobusy/trolejbusy.
- Typ vozu, rok výroby a SPZ: [seznam-autobusu.cz](https://seznam-autobusu.cz) se souhlasem
  provozovatele (#18). Podmínky: **uvést zdroj**, stahovat **jako uživatel** (přes prohlížeč),
  **nezatížit server**. Data jsou v repu: `data/vozovy-park.csv` (+ `vozovy-park.meta.json`
  s datem stažení), převodní tabulka dopravce z GTFS → `iddopravce` webu v
  `data/vozovy-park-dopravci.csv` (nového dopravce PID doplnit ručně). Build z nich
  vyrobí `dist/data/vozovy-park.json`.
  - Obnova zhruba jednou měsíčně, **jen na Macu** (potřebuje Safari kvůli ochraně webu; na jiném
    OS se nespouští, data jsou v repu): `cargo xtask vozovy-park` (~1 h, Safari, stránka
    za 30 s; přerušený běh naváže z `.vozovy-park-cache/`, `--fresh` stáhne vše znovu), pak
    commit obou souborů. Jednou je potřeba zapnout v Safari *Vývojář → Povolit vzdálenou
    automatizaci*. Pauzu mezi stránkami nezkracovat a ochranu webu neobcházet.
- Budoucí přechod na Golemio API: implementovat trait
  `pid_core::timetable::query::DepartureSource`.
