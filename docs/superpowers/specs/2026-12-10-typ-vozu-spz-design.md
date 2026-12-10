# Typ vozu a SPZ ze seznam-autobusu.cz (#18)

Story #18 epiku #10 *Detail vozu*. Navazuje na #17 (výbava z feedu). Zdroj dat ověřený v #24.

## Proč

V aplikaci chci u vozu vidět typ a SPZ jako **vlastní data**, ne jen odkaz na cizí stránku.
Mají být v detailu jízdy, uložené k jízdě a ve statistikách („nejčastěji jezdím v 15T“).
Feed PID typ ani SPZ nemá (`license_plate` je prázdné). Jediný použitelný zdroj je
seznam-autobusu.cz.

## Souhlas a podmínky provozovatele (10. 12. 2026)

- uvést zdroj dat,
- export nedá, data si smíme stáhnout **jako uživatel**,
- **nezatížit server**.

Data jsou na webu veřejná, takže soubor s nimi může být ve veřejném repu i v aplikaci.

## Ověřeno na živých datech (10. 12. 2026)

Vzorek čísel vozů z živého feedu PID (`vehicle.label`) byl porovnán s webem:

- **Číslo vozu z feedu = evidenční číslo na webu**, u DPP (tramvaj, autobus) i u regionálních
  dopravců (ARRIVA CITY, OAD Kolín, ČSAD AUTOBUSY ČB s pětimístnými čísly, BusLine KHK).
  Normalizace podle dopravce není potřeba.
- Web k číslu přidává **římskou příponu**, když stejné číslo dřív nesl jiný vůz
  (`3886/II`, `1939VIII`). Parser ji musí odstranit.
- **Dopravce linky (GTFS) nemusí být majitel vozu.** Při subdodávkách jezdí vůz jiného
  dopravce. Příklad: vůz 7488 na lince ČSAD Benešov patří podle webu COMETT PLUS.
  Hledání podle samotného čísla (níže) je proto nutné, nejen pojistka.
- Přehled `seznam?iddopravce=…` ukazuje vozy, které má dopravce **aktuálně**. Vůz jiného
  dopravce se tam nenajde.
- Městská doprava Kolín (čísla jako 54975) na webu není. Takové vozy prostě typ mít nebudou.

## Cíle

1. Příkaz **`cargo xtask vozovy-park`** (jen macOS) stáhne pomalu přes Safari přehledy vozů
   dopravců PID a zapíše **`data/vozovy-park.csv`** do repa.
2. Sestavení (`cargo xtask dist`) soubor převede a přibalí do `dist/data/`. Aplikace ho
   načte a podle **dopravce + evidenčního čísla** najde typ, rok výroby a SPZ.
3. Typ (a rok) je vidět na kartě jízdy, v detailu jízdy a u probíhající jízdy. V detailu
   jízdy je navíc odkaz na stránku vozu a uvedený zdroj a stáří dat.
4. Typ vozu se **ukládá k jízdě** (nový sloupec v Google tabulce). SPZ se doplní, pokud
   není vyplněná ručně.
5. Statistiky mají nový seznam **„Typy vozů“**.

## Mimo rozsah / nechceme

- **Obcházet ochranu webu** (Websupport proof-of-work) skriptem bez prohlížeče, nebo
  stahovat rychleji než jednu stránku za ~30 s. To by porušilo podmínky.
- Stahovat v GitHub Actions. Ochrana webu to nepustí a podmínka „jako uživatel“ to vylučuje.
- Stahovat stránky jednotlivých vozů, fotky, nátěry nebo historii. Bereme jen přehled vozů
  dopravce.
- Dotazovat se na seznam-autobusu.cz za běhu aplikace (CORS, zátěž serveru).
- Samostatný údaj „výrobce“. Přehled vozů ho nemá a název typu výrobce obsahuje
  („Škoda 15T3“, „KHMC Mercedes-Benz Sprinter 519“). Typ přebíráme tak, jak je na webu.
- Metro a vlaky. Feed u nich evidenční číslo vozu nemá.
- Samostatná obrazovka „detail vozu“. Údaje se přidají do stávajících míst.

## Přístupy (zvažované)

| | Popis | Pro | Proti |
|---|---|---|---|
| **A (vybráno)** | `cargo xtask vozovy-park` ovládá Safari přes `safaridriver` (W3C WebDriver), HTML parsuje Rust | jeden opakovatelný příkaz, parser testovatelný na uložených stránkách, vše v Rustu | jen macOS, v Safari nutné jednou zapnout vzdálenou automatizaci, běh ~1 h |
| B | skript (JS) spuštěný uživatelem v konzoli Safari / záložka, stáhne CSV | nejdoslovněji „jako uživatel“, funguje i na Windows | logika mimo Rust, hůř testovatelná, záložka musí zůstat otevřená, CSV se přesouvá ručně |
| C | stahuje Claude přes Safari MCP v sezení | žádný kód na stahování | obnova závisí na sezení s Claudem, nejde zopakovat ani otestovat |

Vybrali jsme A: opakovatelné a testované. Uživatel aktualizuje data na Macu.

## Stahování: `cargo xtask vozovy-park`

### Průběh

1. Spustí `safaridriver --port <volný port>` jako podproces a přes HTTP (`ureq`, do
   `xtask/Cargo.toml` se přidá, zatím je jen v `gtfs-prep`)
   založí WebDriver session. Na konci session ukončí a podproces zastaví, i při chybě nebo
   Ctrl+C.
   - Pokud session nejde založit, protože je vypnutá vzdálená automatizace, příkaz vypíše
     návod: Safari → Nastavení → Pro pokročilé → zobrazit funkce pro vývojáře; menu
     Vývojář → Povolit vzdálenou automatizaci (případně jednou `safaridriver --enable`).
2. Pro každého dopravce z **převodní tabulky** (níže) načte
   `https://seznam-autobusu.cz/seznam?prov=1&iddopravce={id}&page={n}` pro n = 1, 2, …,
   dokud stránka neobsahuje odkaz na další stránku.
   - Navigace přes WebDriver `POST /session/{id}/url`, HTML přes `GET /session/{id}/source`.
   - Stránku se zkontroluje, že **není** ochranná „Checking your browser… / Protected by
     Websupport“. Pokud je, počká se, než prohlížeč ověření dokončí (stránka se sama
     přesměruje), a teprve pak se čte. Žádné vlastní řešení úlohy.
   - Tvar URL je ověřený: `prov=1` = jen provozní vozy, stránka po 100 vozech, odkazy
     `?page=N&iddopravce=…&prov=1`.
3. **Pauza 30 s** mezi načteními stránek (konstanta; nesnižovat pod 20 s).
4. Každá stažená stránka se uloží do `.vozovy-park-cache/{iddopravce}-{page}.html`
   (v `.gitignore`). Při dalším spuštění se stránky z cache **mladší než 7 dní** znovu
   nestahují, takže přerušený běh naváže. Parametr `--fresh` cache ignoruje.
5. Po stažení všech stránek se HTML rozparsuje a zapíše se CSV. Na konci vypíše souhrn:
   počet vozů po dopravcích a dopravce, kteří nevrátili nic (podezřelé).

Odhad: DPP ~30 stránek, ostatní 1–5 stránek, celkem ~80–120 stránek ≈ 1 h.

### Parsování přehledu vozů

- Tabulka vozů: každý vůz zabírá **dva řádky** `<tr>`. První má třídu `car-line` a
  `data-car-id`, buňky `td.plates` (SPZ), výrobní číslo, typ, rok výroby, šrot, vozovna a
  poznámka. Druhý má `td.numbers` (evidenční číslo) a `td.current-operator` (dopravce,
  „od–do“) a nátěr. Řádky se párují podle pořadí.
- Bere se: evidenční číslo, typ (text buňky, oříznutý), rok výroby (číslo nebo prázdné),
  SPZ (aktuální, první hodnota v `td.plates`). Vozy bez evidenčního čísla se přeskočí.
- **Evidenční číslo**: aktuální je ve zvýrazněném `span.number` (třída `bold`). Pokud jich
  je víc, bere se zvýrazněné, jinak první. Z hodnoty se odstraní římská přípona
  (`/II`, ` II`, `VIII` za číslicemi), zůstanou jen číslice.
- **Dopravce řádku**: vůz se přiřadí dopravci, jehož přehled se stahuje (přehled ukazuje
  jeho aktuální vozy). Kdyby se stejný vůz (`data-car-id`) objevil u dvou dopravců, nechá
  se ten, jehož název v `td.current-operator` odpovídá nadpisu stránky („{název}: vozový
  park“). Druhý výskyt se zahodí. (Rozhodnuto při návrhu.)
- Parser je čistá funkce `&str → Vec<Vozidlo>` testovaná na uložených vzorcích HTML
  v `crates/…/tests/fixtures/` (jedna malá stránka, jedna stránka DPP). Výběr crate pro
  HTML (např. `scraper`) je na implementaci. Patří do xtasku, ne do aplikace.

### Převodní tabulka dopravců

`data/vozovy-park-dopravci.csv` (ručně udržovaná, v repu):

```
gtfs_nazev,iddopravce
"Dopravní podnik hl. m. Prahy, akciová společnost",106
...
```

- Klíčem je **název dopravce přesně jako v GTFS `route_sub_agencies.txt`** (`sub_agency_name`).
  To je i hodnota `Ride.operator` a `operator` u spoje. `sub_agency_id` mezi verzemi GTFS
  stabilní být nemusí.
- Počáteční obsah: 33 dopravců z komentáře v #24 (KAD BUS na webu není, vlaky a přívoz
  vynechány). Názvy se zkopírují z aktuálního GTFS.
- Nový dopravce v PID = ruční doplnění řádku. `cargo xtask vozovy-park` vypíše dopravce
  z aktuálního GTFS (pokud je k dispozici v `.gtfs/`), kteří v tabulce chybí.

### Výstup `data/vozovy-park.csv`

```
dopravce,cislo,typ,rok,spz
"Dopravní podnik hl. m. Prahy, akciová společnost",9301,Škoda 15T3,2014,
"Kokořínský SOK s.r.o.",1358,KHMC Mercedes-Benz Sprinter 519 CDI City,2018,4SL 7152
```

- `dopravce` = GTFS název z převodní tabulky (ne název z webu).
- Seřazeno podle dopravce a čísla, aby byl diff mezi aktualizacemi čitelný.
- První řádek komentáře nebo samostatný soubor `data/vozovy-park.json` s metadaty:
  `{"stazeno": "2026-12-10"}`. Forma je na implementaci, datum musí být dostupné aplikaci.
- Odhad ~3–4 tisíce řádků, ~200 kB. Commit dělá uživatel ručně.

## Sestavení

- `cargo xtask dist` načte `data/vozovy-park.csv` (pokud existuje) a zapíše do
  `dist/data/` kompaktní soubor pro aplikaci, s datem stažení. Formát je na
  implementaci: JSON nebo postcard jako `.pidt`. Klíč je (dopravce, číslo).
- Soubor jde do stejného mechanismu jako jízdní řád (`data/manifest.json` nebo vlastní
  záznam). Service worker ho cachuje a s novým sestavením se obnoví.
- Chybějící soubor = aplikace funguje jako dosud, jen bez typů.
- GitHub Actions nic nestahuje, jen přibalí, co je v repu.

## Aplikace

### Vyhledání vozu

`pid-core`: `VozovyPark::najdi(dopravce: &str, cislo: &str) -> Option<&Vozidlo>`

1. přesná shoda (dopravce, číslo),
2. jinak samotné číslo, ale **jen pokud je v celém souboru jednoznačné** (subdodávky
   a zapůjčené vozy, viz „Ověřeno“; soubor obsahuje jen dopravce PID, takže kolizí je
   málo),
3. jinak nic.

Odkaz na web pak vede na dopravce **nalezeného vozu**, ne dopravce linky.

Číslo i dopravce se před porovnáním ořežou. Soubor se načte líně, až bude potřeba (podobně
jako jízdní řád), a drží se v `AppState`.

### Zobrazení

- **Karta jízdy** (`components.rs`, dnes „· vůz 9301 · SPZ ♿ ❄“): za číslo přidat typ
  a rok, např. `vůz 9301 · Škoda 15T3 (2014) ♿ ❄`. SPZ jako dosud. Typ se bere
  z `Ride.vehicle_type`; když je prázdný, tak z vozového parku.
- **Detail jízdy** (`edit.rs`, režim čtení i úprav):
  - řádek „Typ: Škoda 15T3 · výroba 2014“,
  - odkaz **„Vůz na seznam-autobusu.cz ↗“**, URL
    `https://seznam-autobusu.cz/seznam?prov=1&iddopravce={id}&ciselnaRada={číslo}`.
    Když se najde jeden vůz, web přesměruje rovnou na jeho detail. Jen pokud je dopravce
    v převodní tabulce a vůz má číslo. Převodní tabulka (dopravce → iddopravce) proto musí
    být v aplikaci také, přibalená ve stejném datovém souboru.
  - drobně „Data: seznam-autobusu.cz, stav k {datum}“ (splňuje uvedení zdroje).
- **Probíhající jízda** (`home.rs`): typ pod číslem vozu, pokud je znám.
- **O aplikaci / nastavení**: řádek se zdrojem dat (seznam-autobusu.cz) vedle zdroje PID.

### Uložení k jízdě

- Nové pole `Ride.vehicle_type: String` (`#[serde(default)]`, prázdné = neznámý) a nový
  sloupec **`vehicle_type`** na konci `HEADERS` v `sheet.rs` (30. sloupec, `LAST_COL` = "AD").
  Postup jako u `equipment` v #17 včetně `columns_to_append`. Rok se neukládá, stačí typ.
- Kdy se plní (stejná místa jako výbava v #17):
  - `realtime::fill_vehicle` po doplnění čísla vozu z feedu,
  - ruční změna čísla vozu (`on_vehicle_changed`, `home.rs`, `edit.rs`).
- Pravidla (pořadí zdrojů rozhodnuto při návrhu):
  - `vehicle_type`: 1) vozový park, 2) když vůz v souboru není, `vehicle_type` z jiné jízdy
    stejného vozu (obdoba `known_plate`), 3) jinak prázdné.
  - `license_plate`: SPZ, kterou uživatel **u této jízdy** zadal ručně, se nikdy
    nepřepíše. Jinak: 1) vozový park, 2) když vůz v souboru není nebo SPZ nemá,
    `known_plate` z dřívějších jízd (dnešní chování), 3) jinak prázdné. Vozový park má
    přednost před historií jízd, protože historie se páruje jen podle čísla a může být
    zastaralá.
  - Jedna sdílená funkce v `pid-core` (např. `fill_from_fleet(ride, fleet, all_rides,
    plate_manual: bool)`) volaná ze všech tří míst (`realtime::fill_vehicle`,
    `on_vehicle_changed` / `home.rs`, `edit.rs`), aby pořadí bylo všude stejné.
  - Při změně čísla vozu platí dnešní logika (`on_vehicle_changed` nuluje SPZ původního
    vozu), potom doplnění podle pravidel výše.
  - Plnění **počká na načtení vozového parku**. Když se soubor nepodaří načíst (offline
    před prvním stažením), typ zůstane prázdný. Zobrazení a statistiky to pak řeší
    fallbackem na vozový park, takže chybí jen uložená hodnota.
  - Typ ručně upravovat nejde (pole v úpravě jízdy jen zobrazuje).
- Staré jízdy se zpětně **nedoplňují** automaticky. Zobrazení u nich bere typ z vozového
  parku, pokud tam vůz je.

### Statistiky

- `pid-core/stats.rs`: `by_vehicle_type: Vec<(String, u32)>` počítané z
  `Ride.vehicle_type`, s fallbackem na vozový park při prázdném poli. Obrazovka statistik:
  `CountList` „Typy vozů“ za „Dopravci“.
- V seznamu „Vozy“ u čísla také typ, pokud je znám.

## Kritéria přijetí

- [ ] *Když* na Macu spustím `cargo xtask vozovy-park`, *pak* se otevře Safari, stránky
  se načítají nejvýš jednou za 30 s a na konci vznikne `data/vozovy-park.csv` se souhrnem
  počtu vozů po dopravcích.
- [ ] *Když* běh přeruším a spustím znovu, *pak* už stažené stránky (mladší 7 dní) znovu
  nestahuje.
- [ ] *Když* je vypnutá vzdálená automatizace Safari, *pak* příkaz vypíše, jak ji zapnout.
- [ ] *Když* v detailu jízdy je vůz s číslem a dopravcem z tabulky, *pak* vidím typ
  a rok výroby, odkaz na stránku vozu na seznam-autobusu.cz a zdroj se stavem dat.
- [ ] *Když* se k nové jízdě doplní číslo vozu (z feedu nebo ručně), *pak* se uloží typ
  vozu a SPZ, pokud SPZ nebyla vyplněná ručně.
- [ ] *Když* vůz ve vozovém parku není, *pak* se typ nezobrazí a vše funguje jako dosud.
- [ ] *Když* otevřu statistiky, *pak* vidím seznam „Typy vozů“.
- [ ] Stará verze aplikace, která o sloupci `vehicle_type` neví, jízdy v tabulce
  nepoškodí (ověřit jako v #17).

## Testy

- Parser přehledu vozů na uložených fixture stránkách: dvouřádkové vozy, chybějící SPZ,
  chybějící rok, římská přípona čísla (`1939VIII` → `1939`), duplicitní `data-car-id`,
  detekce další stránky a detekce ochranné stránky Websupport.
- `VozovyPark::najdi`: přesná shoda, fallback na jednoznačné číslo, nejednoznačné číslo →
  nic.
- Pravidla plnění `vehicle_type` / `license_plate`: ruční SPZ se nepřepíše, vozový park
  má přednost před `known_plate`, fallback na historii, když vůz v souboru není.
- `sheet.rs`: nový sloupec v `HEADERS`, round-trip jízdy.
- Statistiky `by_vehicle_type`.
- Komunikace se `safaridriver` se automaticky netestuje, ověří se ručně jedním během.

## Na implementaci

- Crate pro parsování HTML a formát souboru v `dist/data/`.
- Přesný vzhled řádků (CSS), umístění odkazu v detailu.
- Jak přesně čekat na dokončení ochranné stránky (polling `source` s timeoutem).
