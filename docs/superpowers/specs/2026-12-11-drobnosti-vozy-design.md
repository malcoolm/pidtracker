# Drobnosti po typu vozu a ručním typu (#40) – krátký návrh

Story: #40 (navazuje na #18 a #38). Navazující story: #48 (výběr vozu z duplicit).

## Proč

Závěrečné kontroly #18 a #38 našly drobnosti, které mohou zmást nebo dát nepřesný údaj.
Rozbor duplicit ve vozovém parku (11. 12. 2026) ukázal, že evidenční číslo není unikátní:
169 čísel má víc vozů, aplikace z nich dnes vybírá náhodně. Příčiny:

- 125× provozní autobus a provozní vůz metra DPP (autobus má na webu římskou příponu, metro ne);
- 29× provozní vůz a historický / v dílnách / odstavený;
- ~9× chyba parseru: číslo s pomlčkou nebo písmeny se ořízne na úvodní číslice (ARRIVA „71-1101“ → „71“);
- 6× opravdu nejednoznačné (ARRIVA autobusy 01, 02, 05; ARRIVA STŘEDNÍ ČECHY 9822; ARRIVA CITY 8851; Vega Tour 246).

## Cíle

1. **Parser** čte celé evidenční číslo (pomlčky, písmena), jen bez římské přípony (`<sup>` i přípona
   oddělená mezerou) – Golemio ji neposílá.
2. **Stav vozu** ze seznam-autobusu.cz (CSS třída `original-state-<kód>` řádku vozu: `zar` provozní,
   `dilny`, `doco`, `muz`, …) se ukládá jako kód: CSV sloupec `stav`, `FleetVehicle::state`
   (`#[serde(default)]`, starý CSV i JSON bez stavu se dál načtou).
3. **Předvolba** (`pid_core::fleet::preferred`): víc vozů se stejným dopravcem a číslem → provozní
   (`zar`) před ostatními, mezi nimi nejvyšší rok výroby; shoda na prvním místě = žádný vůz.
   Hledání jen podle čísla (subdodávky) zůstává: jen když má číslo jediný vůz.
4. `cargo xtask vozovy-park` vypíše čísla, která zůstala nejednoznačná (stejné pravidlo jako aplikace).
5. **Převzetí z dřívějších jízd** (`known_type`, `known_plate`, offline): přednost má nejnovější jízda
   se stejným dopravcem a číslem; jinak podle samotného čísla, jen když se všechny takové jízdy
   shodují na hodnotě. Statistika „Nejčastější vozy“ seskupuje podle dopravce a čísla.
6. **„Stav k“** = datum nejstarší stránky použité z cache (čerstvě stažená = dnes), v časové zóně PID.
7. **Zápis** `vozovy-park.csv` a `vozovy-park.meta.json` přes dočasný soubor a přejmenování.
8. **Offline po aktualizaci:** `data/vozovy-park.json` je v seznamu přednačtení service workeru
   (patří k sestavení, s novou verzí se mění; dnes ho SW ukládá do cache aplikace, která se s novou
   verzí maže).
9. **Úprava jízdy:** pole „Typ vozu“ se předvyplní, když se vozový park načte později, dokud do něj
   uživatel nepsal; řádek „Typ: …“ pod polem ukazuje psaný typ (rok jen, když se shoduje s vozovým
   parkem; odkaz na vůz zůstává).
10. Číslo vozu jen z mezer = bez čísla všude v aplikaci (`trim()`).
11. Sezónní vzhled se při startu nastaví jednou.

## Nečíle

- Výběr z více vozů v aplikaci (#48).
- Druh vozidla (autobus/tramvaj/metro) ve vozovém parku – stav a rok duplicity řeší.
- Starý typ po změně čísla ve staré verzi aplikace – vypuštěno (nejde odlišit od ručního typu,
  zařízení jsou aktualizovaná).

## Přístupy

- **Předvolba:** (a) nejednoznačné = nic (dnes by zahodilo 169 čísel), (b) nejnovější rok,
  (c) **stav, pak rok** – zvoleno uživatelem; (b) samo by u 29 čísel mohlo vybrat novější, ale
  odstavený vůz.
- **Vyřadit metro z dat** – ústupová varianta, není potřeba.

## Na implementátorovi

Tvar funkcí a testů; pořadí v řádku výběru pro #48 se neřeší. Po změně parseru se CSV přegeneruje
z cache (`cargo xtask vozovy-park`, cache platí 7 dní, stažená 10. 12.) – Safari není potřeba.
