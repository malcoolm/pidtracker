# Hlídání rychlosti aplikace mezi sestaveními – návrh (#51)

## Proč

Pojistka, aby se aplikace časem nepozorovaně nezpomalovala. Dnes je rychlá, proto jde o trend
mezi sestaveními, ne o ladění výkonu.

## Rozhodnuto s uživatelem

- Postaveno na základu z #50: Safari přes `safaridriver`, vestavěný server, připravená data.
- Výpočty měří aplikace sama značkami `performance.mark`/`measure`. Obrazovky měří test jako
  čas od klepnutí do vykreslení výsledku.
- `cargo xtask perf --fetch-gtfs | --gtfs <cesta>`. Jízdní řád je povinný.
- Každá operace 5× (po jednom zahřívacím běhu), ukládá se medián v ms.
- Výsledky se připisují do `perf/vysledky.csv` v repu. Commituje uživatel.
- Počítač je v souboru označený modelem Macu (`sysctl hw.model`, např. `Mac18,1`), nikdy jeho
  jménem: repo je veřejné a jméno počítače často obsahuje jméno majitele.
- Porovnání s posledním řádkem ze stejného modelu:
  - zpomalení o víc než 20 % a zároveň aspoň o 50 ms je varování;
  - jiná verze jízdního řádu je poznámka;
  - kód ukončení zůstává 0.
- Aplikace dostane jen měřicí značky. Na telefonu nic nedělají a nic neodesílají.

## Měřené operace

| Sloupec | Co | Kdo měří |
|---|---|---|
| `spusteni_ms` | od začátku načítání stránky po připravený jízdní řád (značka `pt:ready`) | aplikace |
| `jizdni_rad_ms` | stažení, dekódování a sestavení indexu jízdního řádu (`timetable_loader::load`, měření `pt:jizdni-rad`) | aplikace |
| `spojeni_ms` | `ix.plan` pro Malovanka → Národní třída, odjezd teď (měření `pt:spojeni`) | aplikace |
| `odjezdy_ms` | `ix.departures` pro Malovanku (měření `pt:odjezdy`) | aplikace |
| `historie_ms` | menu → Historie (výchozí filtr Já), přepnutí na Vše, vykreslení 500 jízd | test |
| `statistiky_ms` | menu → Statistiky (výchozí Měsíc), přepnutí na Celkem, karta s kilometry | test |

Obrazovky test kontroluje každých 5 ms. Safari zaokrouhluje časy na zhruba 1 ms, takže u
`odjezdy_ms` jde hlavně o šum; varování to nevyvolá kvůli spodní hranici 50 ms.

## Formát `perf/vysledky.csv`

`build,datum,pocitac,jizdni_rad,spusteni_ms,jizdni_rad_ms,spojeni_ms,odjezdy_ms,historie_ms,statistiky_ms`

- `build` je ID sestavení (`0.12.0+3e8d87c.202612111400`).
- `datum` je čas běhu v ISO formátu.
- `jizdni_rad` je totožnost jízdního řádu z `dist/data/manifest.json`: platnost feedu a velikost
  dat (`2026-12-11..2026-12-24/1571814B`). Název souboru nestačí, obsahuje čas sestavení.

## Mimo rozsah

- Měření na iPhonu.
- Běh v CI.
- Grafy.
