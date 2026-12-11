//! Výsledky měření: medián, řádky `perf/vysledky.csv` a porovnání s minulým buildem.

use std::io::Write as _;
use std::path::Path;

use anyhow::{Result, bail};

/// Měřené operace v pořadí sloupců.
pub const OPS: [&str; 6] = ["spusteni_ms", "jizdni_rad_ms", "spojeni_ms", "odjezdy_ms", "historie_ms", "statistiky_ms"];
pub const HEADER: &str = "build,datum,pocitac,jizdni_rad,spusteni_ms,jizdni_rad_ms,spojeni_ms,odjezdy_ms,historie_ms,statistiky_ms";

/// Zpomalení se hlásí nad 20 % a zároveň aspoň o 50 ms (šum na malých číslech).
const WARN_RATIO: f64 = 1.2;
const WARN_MIN_MS: u32 = 50;

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub build: String,
    pub datum: String,
    /// Model Macu (`hw.model`), nikdy jméno počítače.
    pub pocitac: String,
    /// Totožnost jízdního řádu (`timetable_id`: platnost feedu a velikost dat).
    pub jizdni_rad: String,
    pub ms: [u32; 6],
}

/// Totožnost jízdního řádu z `manifest.json`: platnost feedu a velikost dat, bez času sestavení
/// (ten je v názvu souboru a lišil by se při každém měření).
pub fn timetable_id(manifest: &serde_json::Value) -> String {
    let s = |k: &str| manifest[k].as_str().unwrap_or("?").to_string();
    format!("{}..{}/{}B", s("feed_start"), s("feed_end"), manifest["bytes"].as_u64().unwrap_or(0))
}

/// Medián; prázdný vstup = `NaN`.
pub fn median(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}

/// Řádek výsledků; chybějící hodnota (operace se nezměřila) = chyba, nula se nezapíše.
pub fn row_from(build: &str, datum: &str, pocitac: &str, jizdni_rad: &str, values: &[Option<f64>; 6]) -> Result<Row> {
    let mut ms = [0u32; 6];
    for (i, v) in values.iter().enumerate() {
        match v {
            Some(x) if x.is_finite() && *x >= 0.0 => ms[i] = x.round() as u32,
            _ => bail!("operace {} se nezměřila", OPS[i]),
        }
    }
    Ok(Row { build: build.into(), datum: datum.into(), pocitac: pocitac.into(), jizdni_rad: jizdni_rad.into(), ms })
}

pub fn to_csv_line(r: &Row) -> String {
    let mut w = csv::WriterBuilder::new().has_headers(false).terminator(csv::Terminator::Any(b'\n')).from_writer(Vec::new());
    let mut rec = vec![r.build.clone(), r.datum.clone(), r.pocitac.clone(), r.jizdni_rad.clone()];
    rec.extend(r.ms.iter().map(u32::to_string));
    w.write_record(&rec).expect("zápis do paměti");
    String::from_utf8(w.into_inner().expect("zápis do paměti")).expect("UTF-8").trim_end().to_string()
}

/// Řádky souboru výsledků; nečitelné řádky přeskočí.
pub fn parse_csv(text: &str) -> Vec<Row> {
    let mut rd = csv::ReaderBuilder::new().has_headers(true).flexible(true).from_reader(text.as_bytes());
    rd.records()
        .filter_map(|r| {
            let r = r.ok()?;
            let mut ms = [0u32; 6];
            for (i, m) in ms.iter_mut().enumerate() {
                *m = r.get(4 + i)?.parse().ok()?;
            }
            Some(Row { build: r.get(0)?.into(), datum: r.get(1)?.into(), pocitac: r.get(2)?.into(), jizdni_rad: r.get(3)?.into(), ms })
        })
        .collect()
}

/// Porovnání s posledním měřením ze stejného modelu Macu.
pub fn compare(history: &[Row], cur: &Row) -> Vec<String> {
    let Some(prev) = history.iter().rev().find(|r| r.pocitac == cur.pocitac) else {
        return vec![format!("první měření na {}", cur.pocitac)];
    };
    let mut out = vec![format!("porovnání s {} ({})", prev.build, prev.datum)];
    if prev.jizdni_rad != cur.jizdni_rad {
        out.push(format!("poznámka: jiný jízdní řád ({} → {}), čísla nejsou úplně srovnatelná", prev.jizdni_rad, cur.jizdni_rad));
    }
    for (i, op) in OPS.iter().enumerate() {
        let (p, c) = (prev.ms[i], cur.ms[i]);
        if f64::from(c) > f64::from(p) * WARN_RATIO && c.saturating_sub(p) >= WARN_MIN_MS {
            let pct = (f64::from(c) / f64::from(p.max(1)) - 1.0) * 100.0;
            out.push(format!("⚠ {op}: {p} → {c} ms (+{pct:.0} %)"));
        }
    }
    out
}

/// Připíše řádek do souboru výsledků (hlavička jen u nového souboru).
pub fn append(path: &Path, r: &Row) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // Prázdný soubor = nový (hlavička); chybějící konec řádku se doplní, ať se řádky neslepí.
    let old = std::fs::read(path).unwrap_or_default();
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
    let mut text = String::new();
    if !old.is_empty() && old.last() != Some(&b'\n') {
        text.push('\n');
    }
    if old.is_empty() {
        text.push_str(HEADER);
        text.push('\n');
    }
    text.push_str(&to_csv_line(r));
    text.push('\n');
    f.write_all(text.as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(pocitac: &str, tt: &str, ms: [u32; 6]) -> Row {
        Row { build: "0.12.0+abc.1".into(), datum: "2026-12-11T14:00:00+01:00".into(), pocitac: pocitac.into(), jizdni_rad: tt.into(), ms }
    }

    #[test]
    fn median_odd_even() {
        assert_eq!(median(&mut [5.0, 1.0, 3.0]), 3.0);
        assert_eq!(median(&mut [4.0, 1.0, 3.0, 2.0]), 2.5);
        assert!(median(&mut []).is_nan());
    }

    #[test]
    fn row_requires_all_values() {
        let err = row_from("b", "d", "Mac", "tt", &[Some(1.0), None, Some(1.0), Some(1.0), Some(1.0), Some(1.0)]).unwrap_err();
        assert!(err.to_string().contains("jizdni_rad_ms"), "{err}");
        let ok = row_from("b", "d", "Mac", "tt", &[Some(1.4), Some(2.6), Some(3.0), Some(4.0), Some(5.0), Some(6.0)]).unwrap();
        assert_eq!(ok.ms, [1, 3, 3, 4, 5, 6]);
    }

    #[test]
    fn csv_roundtrip() {
        let r = row("Mac18,1", "pid-20261211.pidt", [1, 2, 3, 4, 5, 6]);
        assert_eq!(parse_csv(&format!("{HEADER}\n{}\n", to_csv_line(&r))), vec![r]);
        assert!(parse_csv("nesmysl\n").is_empty());
    }

    #[test]
    fn compare_warns_over_20_percent_and_50_ms() {
        let prev = row("Mac18,1", "tt", [300, 100, 10, 10, 10, 10]);
        let cur = row("Mac18,1", "tt", [370, 140, 10, 10, 10, 10]);
        let out = compare(&[prev], &cur);
        assert_eq!(out.iter().filter(|l| l.starts_with('⚠')).count(), 1, "{out:?}");
        assert!(out.iter().any(|l| l.contains("spusteni_ms") && l.contains("300 → 370")), "{out:?}");
    }

    #[test]
    fn compare_skips_other_machine() {
        let out = compare(&[row("Mac15,6", "tt", [1; 6])], &row("Mac18,1", "tt", [999; 6]));
        assert_eq!(out, vec!["první měření na Mac18,1".to_string()]);
    }

    #[test]
    fn compare_notes_other_timetable() {
        let out = compare(&[row("Mac18,1", "a", [1; 6])], &row("Mac18,1", "b", [1; 6]));
        assert!(out.iter().any(|l| l.contains("jiný jízdní řád")), "{out:?}");
    }

    #[test]
    fn timetable_id_ignores_build_time() {
        let a = serde_json::json!({"file": "timetable-20261211-202612111313.pidt", "feed_start": "2026-12-11", "feed_end": "2026-12-24", "bytes": 1234});
        let b = serde_json::json!({"file": "timetable-20261211-202612111314.pidt", "feed_start": "2026-12-11", "feed_end": "2026-12-24", "bytes": 1234});
        assert_eq!(timetable_id(&a), timetable_id(&b));
        assert_eq!(timetable_id(&a), "2026-12-11..2026-12-24/1234B");
    }

    #[test]
    fn append_writes_header_into_empty_file() {
        let dir = std::env::temp_dir().join(format!("pt-perf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("vysledky.csv");
        std::fs::write(&path, "").unwrap();
        let r = row("Mac18,1", "tt", [1, 2, 3, 4, 5, 6]);
        append(&path, &r).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(parse_csv(&text), vec![r]);
    }

    #[test]
    fn append_keeps_row_separate_without_trailing_newline() {
        let dir = std::env::temp_dir().join(format!("pt-perf-nl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("vysledky.csv");
        let a = row("Mac18,1", "tt", [1; 6]);
        std::fs::write(&path, format!("{HEADER}\n{}", to_csv_line(&a))).unwrap();
        let b = row("Mac18,1", "tt", [2; 6]);
        append(&path, &b).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(parse_csv(&text), vec![a, b]);
    }
}
