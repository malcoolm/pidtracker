# PID Tracker – pokyny pro Claude

- Vývoj se řídí procesem v [`docs/proces.md`](docs/proces.md): pracuje se jen na story
  v aktuálním sprintu, stav se eviduje na GitHubu (issues + GitHub Project), Claude drží
  konzistenci a na začátku sezení shrne stav sprintu a nová hlášení `k probrání`.
- Komunikace s uživatelem česky; dokumentace a texty aplikace česky, commit zprávy anglicky
  (conventional commits, odkaz na issue `(#n)`, uzavření `(closes #n)`).
- Práce přímo na `main`, bez větví.
- Vývoj běží na macOS a nemá být vázaný na konkrétní OS (#43): nástroje a závislosti musí jít
  sestavit i na Linuxu a Windows (hlídá workflow „Kontroly na všech OS“). Vývojové úkoly patří
  do `cargo xtask` (`check`, `serve`, `preview`, `dist`), ne do shellových skriptů.
