# Automatické testy aplikace v Safari – návrh (#42, první story)

## Proč

Kontrolní body na iPhonu (`docs/testing-iphone.md`, 29 bodů) dnes prochází člověk ručně na
telefonu. Cíl: co jde ověřit strojem, ověří automat. Člověk na telefonu kontroluje jen to,
co automat neumí: instalaci na plochu, přihlášení Googlem, offline režim a skutečný telefon.
Druhý přínos jsou testy proti návratu chyb: přehrávací skript k #49 chybu spolehlivě zachytil
a po opravě prošel.

## Rozhodnuto s uživatelem

- **Kombinace:** základem jsou skriptované testy, které běží rychle a pokaždé stejně.
  Vizuální body (sezónní vzhled, rozložení) posoudí Claude ze snímků obrazovky, když o to
  uživatel při kontrole před vydáním požádá.
- **Varianta A:** testy jsou příkaz `cargo xtask e2e` v Rustu. Ovládají skutečné Safari přes
  `safaridriver` (W3C WebDriver) a rozšiřují existujícího klienta z
  `xtask/src/fleet/webdriver.rs`. Zamítnuto:
  - Node skript: další požadavek pro vývoj na všech OS (#43).
  - Playwright: vlastní WebKit místo Safari a velká npm závislost.
- **#42 se stane epicem.** Tento dokument popisuje jeho první story. Další story přidají pevnou
  testovací polohu, živá data a běh v CI.

## Cíle první story

1. `cargo xtask e2e [--gtfs <cesta> | --fetch-gtfs | --no-data]`. Bez přepínače se chová jako
   `--no-data`: rychlý běh bez jízdního řádu, testy kilometrů jsou „přeskočeno“. Plný běh je
   `--fetch-gtfs` nebo `--gtfs .gtfs/feed` (rozhodnutí implementace):
   - sestaví aplikaci jako `preview` (`--public-url /`);
   - spustí vestavěný statický server (`preview::serve`) na volném portu v samostatném vlákně;
   - spustí Safari přes `safaridriver`;
   - projde testy a vypíše přehled `✓/✗ název – důvod`;
   - skončí nenulovým kódem, pokud některý test selhal.
2. **Připravená data bez zásahu do aplikace.** Úložiště patří k původu stránky, proto test
   nejdřív otevře aplikaci na `http://127.0.0.1:<port>/`, pak zapíše data a stránku obnoví:
   - zapíše do `localStorage` `pt.me` (testovací e-mail, např. `tester@example.com`) a případně
     přezdívky (`pt.nicknames`);
   - vloží jízdy do IndexedDB `pidtracker` verze 1. Pokud databázi zakládá test, musí vytvořit
     **obě** úložiště jako aplikace (`rides` i `outbox`, klíč `id`, viz `crates/app/src/storage.rs`),
     jinak by aplikace při ukládání padala na chybějícím `outbox`. Tvar jízd je stejný, jaký
     ukládá aplikace (serde JSON `pid_core::ride::Ride`);
   - `pt.me` je v `localStorage` holý řetězec, `pt.nicknames` a `pt.seasonal_look` jsou JSON;
   - jízdy vyrobí v Rustu z `pid_core::ride::Ride` a serializuje přes `serde_json`, aby se při
     změně modelu nerozešly s aplikací.

   Bez `pt.token` aplikace nikdy nesynchronizuje s Google tabulkou, takže ostrá data nejsou ve hře.
   Aplikace jízdy, které nejdou načíst, tiše zahodí. Každý test proto nejdřív ověří, že
   Historie ukazuje očekávaný počet jízd.
3. **Snímky a přehled** do `target/e2e/<čas běhu>/`:
   - `NN-nazev.png` pro body označené jako vizuální;
   - `report.md`: seznam testů s výsledkem a u vizuálních bodů text kontrolního bodu
     (co má Claude na snímku posoudit).
4. **Testy první story**, každý s odkazem na kontrolní bod nebo issue:
   - **#49 – návrat do Historie:** převést skript, který chybu zachytil (zachovaný mimo repo
     v `/private/tmp/claude-501/s/622467200047/scratchpad/safari.mjs` a `seed.js`). 40 jízd po
     jedné denně, okno 390 px. Scénáře:
     - posun na 0 %, 40 % a 95 % výšky stránky, pak otevřít první jízdu níž než 120 px od horního
       okraje;
     - po otevření úpravy musí být posun 0;
     - po „Uložit“ nebo „Zpět“ musí být upravená jízda celá ve výřezu okna;
     - s filtrem „Vše“ filtr po návratu zůstane;
     - po smazání je posun 0.
   - **AA a AC – úprava jízdy a typ vozu:** předvyplněný typ, ruční typ přežije uložení, změna jen
     čísla vozu vezme typ z vozového parku, vymazaný typ vrátí typ z parku, „vůz Tatra T3“ bez
     čísla, číslo jen z mezer, DPP 3031 → SOR NS 12 electric.
   - **R a S – statistiky:** skloňování „jízda / jízdy / jízd“ a formát kilometrů („0 km“ u
     prázdného období, desetinná čárka pod 10 km) nad připravenými jízdami. Pro hodnotu kilometrů
     připravit jízdu tramvají 22 Malovanka → Národní třída se skutečnými GTFS id z PID a ověřit
     rozsah 3–7 km. Kilometry jen s jízdním řádem; s `--no-data` je test „přeskočeno“.
   - **Y – přepínač sezónního vzhledu:** datum ani vynucení přes `?vanoce=1` nejde použít, protože
     vynucení má přednost před přepínačem (`pid_core::season::effective_season`) a datum v
     Safari podvrhnout nejde. Proto:
     - vždy ověřit, že odškrtnutí se uloží a po obnovení stránky zůstane;
     - v sezóně navíc, že se sezónní třída a sníh hned vypnou a po zaškrtnutí vrátí;
     - mimo sezónu je tato část „přeskočeno – mimo sezónu“.

     Aplikace se kvůli tomu nemění.
   - **AB – O aplikaci:** zdroje dat a písma.
   - **Vizuální (snímek + posouzení):** `?vanoce=1` (I, J, L), `?halloween=1`, štítek linky (M).
5. **Dokumentace:**
   - README: příkaz, jednorázové povolení `safaridriver --enable`, kde najít výsledky;
   - `docs/testing-iphone.md`: u kontrolních bodů pokrytých automatem poznámka „automaticky:
     `cargo xtask e2e`“, ruční kroky zůstávají jen tam, kde automat nestačí.

## Mimo rozsah (další story epicu)

- Pevná testovací poloha a záznam jízdy podle polohy (C).
- Body s živými daty: poloha vozu, zpoždění, výbava (N, O, P, T, U, W, Z).
- Běh v CI na macOS a napojení na testovací verzi z epicu #44.
- iPhone nebo simulátor iOS (zatím jen desktop Safari v okně o velikosti telefonu).
- Automatické volání AI z CI. Snímky posuzuje Claude v sezení na požádání.

## Nechceme

- Test, který zapisuje do Google tabulky nebo potřebuje přihlášení.
- Testy, které náhodně selhávají. Čekat se má na stav stránky (dotazem v smyčce s limitem),
  ne pevnými pauzami, kde to jde.
- Úpravy aplikace jen kvůli testům. Výjimkou jsou stabilní `id` nebo třídy, které jsou
  zároveň rozumné pro kód.

## Omezení

- Jen macOS (Safari). Na jiném OS `e2e` skončí srozumitelnou chybou jako `vozovy-park`.
  `cargo xtask check` testy prohlížeče nespouští, protože CI na Linuxu Safari nemá.
- Safari dovolí jen jednu automatizační session najednou. Obsazenou session ohlásit
  srozumitelně („zavři jiný program, který ovládá Safari“).
- Automatizované okno Safari začíná s prázdným úložištěm, takže každý běh začíná čistý.
- Žádné nové závislosti mimo ty, které xtask už má (ureq, serde_json, anyhow).
- `e2e` sestavuje do stejné složky `dist/` jako `preview` a `dist` a přepíše ji (stejně jako
  `preview` po `serve`). Uvést v README.
- Sdílený klient WebDriveru nesmí mít text chyby vázaný na `vozovy-park` a musí rozlišit
  obsazenou session („jiný program ovládá Safari“) od nepovolené automatizace.
- Velikost okna přibližně telefon (390 × 844). Desktop Safari nemá mobilní emulaci, jde jen
  o šířku rozložení.

## Nechává se na implementaci

- Rozdělení kódu: navrhuji `xtask/src/e2e/` (`mod.rs` = spuštění a přehled, `scenarios.rs` =
  testy, `seed.rs` = data). Klient WebDriveru se přesune do sdíleného `xtask/src/webdriver.rs`
  (screenshot, execute async, velikost okna, čekání na podmínku) a `vozovy-park` ho dál používá.
- Jak hledat prvky: přes `execute/sync` a `execute/async` s JavaScriptem, jako v přehrávání
  #49, nebo přes WebDriver `element`. Rozhoduje čitelnost.
- Přesná sada připravených jízd: musí obsahovat jízdy pro statistiky (různá období, 1 / 2–4 /
  5+ jízd), DPP 3031 a jízdu bez čísla vozu s ručním typem.
