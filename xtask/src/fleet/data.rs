//! Převodní tabulka dopravců, CSV vozového parku a převod pro aplikaci (#18).

use std::collections::{BTreeMap, HashMap};

use anyhow::{Context, Result, bail};
use pid_core::fleet::{FleetFile, FleetOperator, FleetVehicle};
use serde::{Deserialize, Serialize};

use crate::fleet::parse::FleetPage;

/// Řádek `data/vozovy-park-dopravci.csv`: název dopravce z GTFS → `iddopravce` webu.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct OperatorRow {
    #[serde(rename = "gtfs_nazev")]
    pub gtfs_name: String,
    #[serde(rename = "iddopravce")]
    pub site_id: u32,
}

/// Řádek `data/vozovy-park.csv`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FleetRow {
    #[serde(rename = "dopravce")]
    pub operator: String,
    #[serde(rename = "cislo")]
    pub number: String,
    #[serde(rename = "typ")]
    pub vehicle_type: String,
    #[serde(rename = "rok")]
    pub year: Option<u16>,
    #[serde(rename = "spz")]
    pub plate: String,
    /// Kód stavu vozu (`zar` = provozní); starší CSV sloupec nemá.
    #[serde(rename = "stav", default)]
    pub state: String,
    /// ID vozu na webu (`data-car-id`, odkaz `/vuz/{id}`, #48); starší CSV sloupec nemá.
    #[serde(rename = "id", default)]
    pub car_id: Option<u32>,
}

pub fn read_operators(csv: &str) -> Result<Vec<OperatorRow>> {
    csv::Reader::from_reader(csv.as_bytes())
        .deserialize()
        .collect::<Result<Vec<OperatorRow>, _>>()
        .context("čtení převodní tabulky dopravců")
}

/// Řádky CSV ze stažených stránek. Vůz patří stahovanému dopravci; objeví-li se stejný vůz
/// (`car_id`) u víc dopravců, zůstane výskyt, kde je dopravce stránky jeho aktuálním dopravcem.
pub fn build_rows(pages: &[(OperatorRow, Vec<FleetPage>)]) -> Vec<FleetRow> {
    // car_id → (je u aktuálního dopravce, řádek)
    let mut by_car: HashMap<String, (bool, FleetRow)> = HashMap::new();
    for (op, op_pages) in pages {
        for page in op_pages {
            for v in &page.vehicles {
                let current = v.current_operator == page.heading_operator;
                let row = FleetRow {
                    operator: op.gtfs_name.clone(),
                    number: v.number.clone(),
                    vehicle_type: v.vehicle_type.clone(),
                    year: v.year,
                    plate: v.plate.clone(),
                    state: v.state.clone(),
                    car_id: v.car_id.parse().ok(),
                };
                match by_car.get(&v.car_id) {
                    Some((true, _)) => {}
                    Some((false, _)) if !current => {}
                    _ => {
                        by_car.insert(v.car_id.clone(), (current, row));
                    }
                }
            }
        }
    }
    let mut rows: Vec<FleetRow> = by_car.into_values().map(|(_, r)| r).collect();
    rows.sort_by(|a, b| {
        let num = |r: &FleetRow| r.number.parse::<u64>().unwrap_or(u64::MAX);
        // ID vozu jako poslední klíč: stálé pořadí vozů se stejným číslem mezi běhy (méně změn v CSV).
        (a.operator.as_str(), num(a), a.number.as_str(), a.car_id).cmp(&(b.operator.as_str(), num(b), b.number.as_str(), b.car_id))
    });
    rows
}

/// Chyba, pokud dopravce, který měl v předchozím CSV vozy, má teď žádné
/// (změna webu nebo neprošlé ověření by jinak přepsaly dobrá data).
pub fn check_not_worse(rows: &[FleetRow], previous: Option<&str>) -> Result<()> {
    if rows.is_empty() {
        bail!("žádné vozy, CSV se nepřepisuje");
    }
    let Some(prev) = previous else { return Ok(()) };
    let mut before: BTreeMap<String, usize> = BTreeMap::new();
    for r in read_csv(prev)? {
        *before.entry(r.operator).or_default() += 1;
    }
    // Pokles pod polovinu = nejspíš neúplné stažení (chybějící stránky), ne skutečný úbytek vozů.
    let lost: Vec<String> = before
        .into_iter()
        .filter_map(|(op, n)| {
            let now = rows.iter().filter(|r| r.operator == op).count();
            (now * 2 < n).then(|| format!("{op} ({n} → {now} vozů)"))
        })
        .collect();
    if !lost.is_empty() {
        bail!("dopravci s výrazně méně vozy než minule, CSV se nepřepisuje: {}", lost.join(", "));
    }
    Ok(())
}

pub fn write_csv(rows: &[FleetRow]) -> String {
    let mut w = csv::WriterBuilder::new().terminator(csv::Terminator::Any(b'\n')).from_writer(Vec::new());
    for r in rows {
        w.serialize(r).expect("zápis CSV do paměti");
    }
    String::from_utf8(w.into_inner().expect("zápis CSV do paměti")).expect("CSV je UTF-8")
}

pub fn read_csv(csv: &str) -> Result<Vec<FleetRow>> {
    csv::Reader::from_reader(csv.as_bytes())
        .deserialize()
        .collect::<Result<Vec<FleetRow>, _>>()
        .context("čtení vozovy-park.csv")
}

/// Soubor pro aplikaci. Vozy dopravce, který v převodní tabulce není, se vynechají.
pub fn to_fleet_file(rows: &[FleetRow], operators: &[OperatorRow], downloaded: &str) -> FleetFile {
    let index: HashMap<&str, u16> =
        operators.iter().enumerate().map(|(i, o)| (o.gtfs_name.as_str(), i as u16)).collect();
    FleetFile {
        downloaded: downloaded.to_string(),
        operators: operators
            .iter()
            .map(|o| FleetOperator { gtfs_name: o.gtfs_name.clone(), site_id: o.site_id })
            .collect(),
        vehicles: rows
            .iter()
            .filter_map(|r| {
                Some(FleetVehicle {
                    operator: *index.get(r.operator.as_str())?,
                    number: r.number.clone(),
                    vehicle_type: r.vehicle_type.clone(),
                    year: r.year,
                    plate: r.plate.clone(),
                    state: r.state.clone(),
                    car_id: r.car_id,
                })
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::parse::{FleetPage, ScrapedVehicle, parse_page};

    const OPERATORS: &str = include_str!("../../../data/vozovy-park-dopravci.csv");
    const KOKORIN: &str = include_str!("../../tests/fixtures/vozovy-park/kokorinsky-sok-1102-p1.html");

    fn op(name: &str, id: u32) -> OperatorRow {
        OperatorRow { gtfs_name: name.into(), site_id: id }
    }

    fn sv(car: &str, number: &str, current: &str) -> ScrapedVehicle {
        ScrapedVehicle {
            car_id: car.into(),
            number: number.into(),
            vehicle_type: "SOR NB 12".into(),
            year: Some(2020),
            plate: String::new(),
            current_operator: current.into(),
            state: "zar".into(),
        }
    }

    fn page(heading: &str, vehicles: Vec<ScrapedVehicle>) -> FleetPage {
        FleetPage { heading_operator: heading.into(), vehicles, has_next: false }
    }

    #[test]
    fn reads_operator_table_from_repo() {
        let ops = read_operators(OPERATORS).unwrap();
        assert_eq!(ops.len(), 34);
        assert!(ops.iter().any(|o| o.gtfs_name == "ČSAD Střední Čechy , a.s." && o.site_id == 398));
    }

    #[test]
    fn csv_roundtrip_and_sorting() {
        let kok = op("Kokořínský SOK s.r.o.", 1102);
        let rows = build_rows(&[(kok, vec![parse_page(KOKORIN, 1)])]);
        assert_eq!(rows.len(), 9);
        assert_eq!(
            rows[0],
            FleetRow {
                operator: "Kokořínský SOK s.r.o.".into(),
                number: "1357".into(),
                vehicle_type: "KHMC Mercedes-Benz Sprinter 519 BlueTEC".into(),
                year: Some(2016),
                plate: "3SC 3505".into(),
                state: "zar".into(),
                car_id: Some(58451),
            }
        );
        let csv = write_csv(&rows);
        assert!(csv.starts_with("dopravce,cislo,typ,rok,spz,stav,id\n"));
        assert_eq!(read_csv(&csv).unwrap(), rows);

        let a = op("A", 1);
        let numeric = build_rows(&[(a, vec![page("A", vec![sv("1", "1000", "A"), sv("2", "999", "A")])])]);
        assert_eq!(numeric.iter().map(|r| r.number.as_str()).collect::<Vec<_>>(), ["999", "1000"]);
    }

    #[test]
    fn same_number_sorted_by_car_id() {
        let a = op("A", 1);
        let cars: Vec<ScrapedVehicle> = ["30", "4", "200", "17"].iter().map(|c| sv(c, "100", "A")).collect();
        let rows = build_rows(&[(a, vec![page("A", cars)])]);
        assert_eq!(rows.iter().map(|r| r.car_id).collect::<Vec<_>>(), [Some(4), Some(17), Some(30), Some(200)]);
    }

    #[test]
    fn duplicate_car_keeps_current_operator() {
        let rows = build_rows(&[
            (op("A s.r.o.", 1), vec![page("A", vec![sv("77", "100", "B")])]),
            (op("B s.r.o.", 2), vec![page("B", vec![sv("77", "100", "B")])]),
        ]);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].operator, "B s.r.o.");
    }

    #[test]
    fn refuses_to_write_when_operator_empty() {
        let prev = "dopravce,cislo,typ,rok,spz\nABOUT ME s.r.o.,1904,SOR CN 12,2019,\nABOUT ME s.r.o.,1905,SOR CN 12,2019,\n";
        let err = check_not_worse(&rows("DPP", 5), Some(prev)).unwrap_err().to_string();
        assert!(err.contains("ABOUT ME s.r.o."), "{err}");
    }

    fn rows(op: &str, n: usize) -> Vec<FleetRow> {
        (0..n)
            .map(|i| FleetRow { operator: op.into(), number: i.to_string(), vehicle_type: "T".into(), year: None, plate: String::new(), state: String::new(), car_id: None })
            .collect()
    }

    #[test]
    fn csv_without_id_column_reads() {
        let rows = read_csv("dopravce,cislo,typ,rok,spz,stav\nA s.r.o.,1,T,2020,,zar\n").unwrap();
        assert_eq!(rows[0].car_id, None);
    }

    #[test]
    fn refuses_empty_result_even_without_previous() {
        assert!(check_not_worse(&[], None).is_err());
        assert!(check_not_worse(&rows("A", 1), None).is_ok());
    }

    #[test]
    fn refuses_large_drop_for_operator() {
        let prev = write_csv(&rows("DPP", 10));
        let err = check_not_worse(&rows("DPP", 4), Some(&prev)).unwrap_err().to_string();
        assert!(err.contains("DPP"), "{err}");
        assert!(check_not_worse(&rows("DPP", 6), Some(&prev)).is_ok());
    }

    #[test]
    fn to_fleet_file_indexes_operators() {
        let ops = vec![op("A s.r.o.", 1), op("B s.r.o.", 2)];
        let rows = vec![FleetRow {
            operator: "B s.r.o.".into(),
            number: "5".into(),
            vehicle_type: "T".into(),
            year: None,
            plate: "1AB".into(),
            state: "muz".into(),
            car_id: Some(85346),
        }];
        let f = to_fleet_file(&rows, &ops, "2026-12-10");
        assert_eq!(f.downloaded, "2026-12-10");
        assert_eq!(f.operators[usize::from(f.vehicles[0].operator)].site_id, 2);
        assert_eq!(f.vehicles[0].state, "muz");
        assert_eq!(f.vehicles[0].plate, "1AB");
        assert_eq!(f.vehicles[0].car_id, Some(85346));
    }

    #[test]
    fn csv_without_state_column_still_reads() {
        let rows = read_csv("dopravce,cislo,typ,rok,spz\nDP,109,SOR TNS 18,2022,\n").unwrap();
        assert_eq!(rows[0].state, "");
    }

    #[test]
    fn state_goes_from_page_to_row() {
        let mut v = sv("1", "109", "A");
        v.state = "muz".into();
        let rows = build_rows(&[(op("A", 1), vec![page("A", vec![v])])]);
        assert_eq!(rows[0].state, "muz");
    }
}
