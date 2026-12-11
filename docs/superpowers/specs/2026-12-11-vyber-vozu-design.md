# Výběr vozu, když číslu odpovídá víc vozů (#48) – krátký návrh

Story: #48 (navazuje na #40, #38 a #18).

## Proč

Evidenční číslo vozu není unikátní a #40 z víc vozů předvolí provozní a nejnovější. Jezdíme ale
i historickými vozy a chceme je mít u jízdy zapsané správně: typ, rok, SPZ i odkaz na stránku
právě toho vozu.

## Co ukázala data (vozový park z 10. 12. 2026)

- 168 dvojic dopravce + číslo má víc vozů (162× dva, 3× tři, 3× čtyři). 151 z nich je DPP, skoro
  vždy **autobus proti metru nebo tramvaji**. Mezi autobusy je to jen pár čísel (ARRIVA 01–05,
  ARRIVA CITY 8851, ARRIVA STŘEDNÍ ČECHY 9822, Vega Tour, Martin UHER).
- Předvolba z #40 dnes nabízí vůz jiného druhu: u autobusu 4117 a 4161 metro (autobus je
  „v dílnách“) a u tramvaje 6892 autobus.
- **Typ + SPZ** určí vůz ve všech 168 skupinách jednoznačně. Samotný typ se opakuje v 8 skupinách.
- Druh vozidla data nemají a přehled vozů na webu ho neuvádí. V datech ale mají SPZ jen
  autobusy. Tramvaje, metro i trolejbusy SPZ nemají.
- Dnešní odkaz `seznam?prov=1&…&ciselnaRada=…` ukazuje jen provozní vozy, historický vůz jím
  otevřít nejde.

## Cíle

1. **Předvolba podle druhu jízdy** (`pid_core::fleet::preferred`, rozhodnuto uživatelem, varianta B):
   pořadí je (a) vůz pasuje k druhu jízdy, (b) provozní, (c) nejnovější rok. Autobusová jízda
   (`RouteKind::Bus`) pasuje k vozu se SPZ. Tramvaj, trolejbus a metro pasují k vozu bez SPZ.
   U jiného nebo neznámého druhu se pravidlo (a) nepoužije. Shoda na prvním místě znamená, že se
   nic nepředvolí, stejně jako v #40. Platí všude, kde se dnes předvoluje: doplnění z feedu
   u probíhající jízdy, změna čísla nebo dopravce v úpravě, zobrazení.
2. **Nabídka „Který vůz?“** v úpravě jízdy pod polem „Číslo vozu“. Zobrazí se, jen když dopravci
   a číslu z formuláře odpovídá víc vozů, a mění se podle toho, co uživatel právě píše do čísla
   a dopravce.
   - Ukazuje všechny takové vozy, i historické a odstavené. Nahoře jsou vozy pasující k druhu
     jízdy, dál podle pořadí z bodu 1.
   - Řádek obsahuje typ, rok a stav, např. „SOR NB 18 (2018) · provozní“. Když se typ ve skupině
     opakuje, přidá se SPZ: „Iveco Crossway LE CITY 12M (2022) · 2TE 2104 · provozní“. Popisky
     stavů jsou převzaté z legendy webu (ověřeno ve stažených stránkách): `zar` provozní,
     `dilny` v dílnách/v opravě, `doco` dočasně odstaven, `ods` dlouhodobě odstaven, `muz`
     historický/muzejní a další (viz plán). Neznámý kód se ukáže tak, jak je.
   - Vybraný je vůz určený typem a SPZ z formuláře, jinak předvolený vůz.
3. **Výběr vyplní pole Typ vozu a SPZ** ve formuláři (varianta 1, zvolena uživatelem), a to včetně
   prázdné SPZ u vozů bez SPZ. Uloží se jako ruční hodnoty. Výběr má přednost před doplňováním
   při změně čísla v téže úpravě (`change_vehicle`), takže se SPZ předvoleného vozu nesmí vrátit.
   Nový sloupec v tabulce nepřibude.
4. **Který vůz jízda má** (`vehicle_info`, karta, detail, probíhající jízda, statistiky): z vozů
   jízdy s jejím dopravcem a číslem se vezme ten se shodným typem. Když je takových víc,
   rozhodne SPZ (porovnává se bez mezer a bez ohledu na velká a malá písmena). Když se nic
   nenajde, použije se předvolba z bodu 1. Rok a odkaz patří tomuto vozu. Uložený typ, který
   neodpovídá žádnému vozu, se zobrazí bez roku jako dosud (#40).
5. **Přímý odkaz na vůz:** vozový park dostane ID vozu z webu (`data-car-id`, parser ho už čte).
   V CSV přibude sloupec `id` na konci a ve `FleetVehicle` pole s `#[serde(default)]`. Odkaz pak
   vede na `https://seznam-autobusu.cz/vuz/{id}`. Bez ID zůstane dnešní odkaz podle čísla.
   `data/vozovy-park.csv` se přegeneruje ze stažených stránek (cache z 10. 12. platí do 17. 12.,
   Safari není potřeba).

## Mimo rozsah

- Druh vozidla v datech: přehled vozů na webu ho nemá a stahovat stránky jednotlivých vozů
  nechceme (souhlas provozovatele se týká přehledů).
- Rozlišení tramvaje a trolejbusu: obojí je bez SPZ. V datech se to týká jediného čísla (DPP 109),
  tam rozhodne výběr.
- Nabídka při vyhledání jen podle čísla (vůz jiného dopravce, subdodávky). To zůstává, jak je:
  jen jednoznačné číslo.
- Ruční pole „Typ vozu“ (#38) se nemění a slouží pro vozy, které ve vozovém parku nejsou.

## Přístupy

- **Předvolba:** A) jen nabídka, předvolba jako v #40; **B) druh jízdy rozhodne o předvolbě
  a pořadí (zvoleno)**; C) nabídka jen s vozy pasujícího druhu. C zamítnuto, protože při chybě
  odhadu podle SPZ by správný vůz v nabídce chyběl.
- **Uložení výběru:** **1) nabídka vyplní stávající typ a SPZ (zvoleno)**, výběr je pak vidět
  i v tabulce a starší verze ho nepoškodí; 2) nový sloupec s ID vozu z webu je přesnější, ale
  znamená další sloupec, v tabulce nic neříká a zadání chce typ a SPZ.

## Na implementátorovi

- Tvar API ve `fleet.rs`: `find` s druhem jízdy, seznam kandidátů pro nabídku. Dnešní mapa
  `exact` může držet seznam indexů místo předvoleného vozu.
- `ambiguous()` pro výpis v `cargo xtask vozovy-park` počítá bez druhu jízdy (neznámý druh).
- Vzhled nabídky (`<select>` v duchu ostatních polí formuláře).
- Testy: předvolba podle druhu (4117 autobus vs. metro, 6892 tramvaj vs. autobus, 109 shoda),
  určení vozu podle typu a SPZ, výběr historického vozu bez SPZ při současné změně čísla,
  rok a odkaz vybraného vozu, CSV bez sloupce `id` se načte, e2e scénář výběru v úpravě jízdy.
