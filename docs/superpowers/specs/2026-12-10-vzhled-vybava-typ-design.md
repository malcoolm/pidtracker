# Základní vzhled, výbava během jízdy a ruční typ vozu (#25, #27, #38)

Krátký návrh pro tři malé story, které se zpracují spolu. Schváleno 10. 12. 2026.

## Proč

- **#25:** Kdo nechce sezónní vzhled (Vánoce, Halloween), musí ho dnes snášet celé období. Chce
  přepnout zpět na základní vzhled PID.
- **#27:** Během jízdy chce vidět, v jakém voze jede. Typ už se pod číslem vozu ukazuje (#18),
  výbava (♿ ❄ 🔌) ale jen v detailu spoje a v historii.
- **#38:** Vozový park nezná každý vůz (metro, KAD BUS, vozy bez evidenčního čísla) a může se mýlit.
  V historii chce typ vozu doplnit nebo opravit jako volný text. U probíhající jízdy to nechce.

## Přístupy

U každé story je jedna rozumná cesta; zvažované varianty:

- #25: přepínač pro každou sezónu zvlášť (zbytečné, sezóny se nepřekrývají); uložit volbu do
  tabulky (vzhled je vlastnost telefonu, ne jízd); přepínač jen v sezóně (hůř se hledá, nejde
  vypnout dopředu). Zvoleno: jeden přepínač, v zařízení, vidět pořád.
- #27: samostatný řádek „Výbava: ♿ bezbariérový · …“ jako v detailu jízdy (zabírá místo na
  obrazovce, kde je hlavní tlačítko Výstup). Zvoleno: ikony za typem ve stávajícím řádku.
- #38: typ jen jako nápověda bez ukládání (nepřežije synchronizaci). Zvoleno: ukládá se do
  stávajícího sloupce `vehicle_type`.

## Rozhodnuto

### #25 Přepínač na základní vzhled PID

- Nastavení, nová sekce **„Vzhled“**, zaškrtávátko **„Sezónní vzhled (Vánoce, Halloween)“**,
  výchozí zapnuto. Vidět je pořád, i mimo sezónu (tam nic nemění).
- Volba se pamatuje jen v zařízení (localStorage), ne v tabulce.
- Vypnuto = žádná sezóna: barvy, písmo, barva systémové lišty, sníh, ilustrace, vinětky
  i halloweenské dekorace jako mimo sezónu. Projeví se hned, bez obnovení stránky.
- **Ikona aplikace se nemění:** vánoční ikona se volí při sestavení podle data a ikona na ploše
  iPhonu je pevná od přidání na plochu.
- Testovací `?vanoce=1` / `?halloween=1` platí dál i při vypnutém přepínači.

### #27 Výbava během probíhající jízdy

- Na obrazovce probíhající jízdy v řádku pod „Číslo vozu“ za typem ikony výbavy:
  `Škoda 15T3 (2014) · ♿ ❄ 🔌`. Bez typu jen ikony, bez výbavy jen typ, bez obojího nic.
- Ikony jako na kartě v historii (`Equipment::icons`, jen kladné údaje). Výbava se doplňuje
  z feedu (#17); u ručně zadaného čísla se převezme z dřívější jízdy téhož vozu (už funguje).
- Řádek se obnoví, jakmile výbava dorazí z feedu.

### #38 Ruční typ vozu v historii

- Úprava jízdy (historie): pole **„Typ vozu“** (volný text) mezi „Číslo vozu“ a „SPZ“,
  předvyplněné typem, který se u jízdy zobrazuje (uložený, jinak z vozového parku).
- Uložení: zadaný text se uloží do `vehicle_type` a ukazuje se na kartě, v detailu
  i ve statistikách „Typy vozů“.
- Změna čísla vozu v téže úpravě: typ přepsaný uživatelem zůstane; nepřepsaný se doplní podle
  nového vozu jako dosud (obdoba ruční SPZ).
- Vymazané pole = typ u jízdy prázdný, zobrazí se typ z vozového parku, pokud ho vůz má.
- Ručně zadaný typ se nabídne i dalším jízdám téhož vozu, které vozový park nezná (dnešní
  doplňování z historie).
- Obrazovka probíhající jízdy pole pro typ nemá.

## Necháno na implementaci

- Přesné umístění sekce „Vzhled“ v Nastavení a styl.
- Jak předvyplněné pole pozná, že ho uživatel změnil (porovnání s předvyplněnou hodnotou).
- Zda zobrazit ručně zadaný typ i u jízdy bez čísla vozu (doporučeno ano: typ může být známý
  i bez čísla).
- Doplnění z feedu u probíhající jízdy (vůz se doplní až po ruční úpravě) nesmí přepsat
  neprázdný typ.

## Kritéria přijetí

Jsou v issues #25, #27 a #38.
