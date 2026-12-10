//! Řádky Google tabulky.

use std::collections::HashMap;

use chrono::{DateTime, FixedOffset};

use crate::ride::{Ride, RideStatus};

pub const RIDES_SHEET: &str = "rides";
pub const PEOPLE_SHEET: &str = "people";
pub const PEOPLE_HEADERS: [&str; 2] = ["email", "nickname"];

/// Sloupce listu `rides`. Nové sloupce se smí přidávat jen na konec.
pub const HEADERS: [&str; 30] = [
    "id",
    "person",
    "board_stop_id",
    "board_stop_name",
    "route_id",
    "route_short_name",
    "route_type",
    "headsign",
    "trip_id",
    "pattern_id",
    "board_time",
    "alight_stop_id",
    "alight_stop_name",
    "alight_time",
    "board_lat",
    "board_lon",
    "alight_lat",
    "alight_lon",
    "status",
    "deleted",
    "created_at",
    "updated_at",
    "app_version",
    "data_version",
    "vehicle",
    "operator",
    "license_plate",
    "note",
    "equipment",
    "vehicle_type",
];
pub const LAST_COL: &str = "AD";

/// Kolik sloupců přidat do mřížky listu, aby se vešlo `needed` sloupců
/// (nový list Google má jen 26, zápis za mřížku API odmítne).
pub fn columns_to_append(column_count: usize, needed: usize) -> usize {
    needed.saturating_sub(column_count)
}

/// Písmeno sloupce tabulky (1 → A, 27 → AA).
pub fn column_letter(mut n: usize) -> String {
    let mut out = Vec::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        out.push(b'A' + rem as u8);
        n = (n - 1) / 26;
    }
    out.reverse();
    String::from_utf8(out).expect("jen písmena A–Z")
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum RowError {
    #[error("chybí povinný sloupec {0}")]
    Missing(&'static str),
    #[error("neplatná hodnota ve sloupci {0}")]
    Invalid(&'static str),
}

pub struct ParsedRows {
    /// (číslo řádku v tabulce od 1, jízda)
    pub rides: Vec<(u32, Ride)>,
    pub skipped: u32,
    /// id → číslo řádku pro všechny řádky s vyplněným id, i nečitelné (aby se přepsaly, ne zdvojily).
    pub row_ids: HashMap<String, u32>,
    /// První řádek je skutečně hlavička (list nebyl seřazen i s ní). Prázdný list je v pořádku.
    pub header_ok: bool,
}

/// Řádek vypadá jako hlavička listu `rides` (nebo je prázdný).
pub fn headers_valid(row: &[String]) -> bool {
    let has = |name: &str| row.iter().any(|c| c.trim() == name);
    row.iter().all(|c| c.trim().is_empty()) || (has("id") && has("board_time"))
}

fn opt_str(v: &Option<String>) -> String {
    v.clone().unwrap_or_default()
}

fn opt_num<T: ToString>(v: Option<T>) -> String {
    v.map(|x| x.to_string()).unwrap_or_default()
}

fn opt_time(v: &Option<DateTime<FixedOffset>>) -> String {
    v.map(|t| t.to_rfc3339()).unwrap_or_default()
}

pub fn to_row(r: &Ride) -> Vec<String> {
    vec![
        r.id.clone(),
        r.person.clone(),
        r.board_stop_id.clone(),
        r.board_stop_name.clone(),
        r.route_id.clone(),
        r.route_short_name.clone(),
        opt_num(r.route_type),
        r.headsign.clone(),
        r.trip_id.clone(),
        opt_num(r.pattern_id),
        r.board_time.to_rfc3339(),
        opt_str(&r.alight_stop_id),
        opt_str(&r.alight_stop_name),
        opt_time(&r.alight_time),
        opt_num(r.board_lat),
        opt_num(r.board_lon),
        opt_num(r.alight_lat),
        opt_num(r.alight_lon),
        r.status.as_str().to_string(),
        if r.deleted { "TRUE" } else { "FALSE" }.to_string(),
        r.created_at.to_rfc3339(),
        r.updated_at.to_rfc3339(),
        r.app_version.clone(),
        r.data_version.clone(),
        r.vehicle.clone(),
        r.operator.clone(),
        r.license_plate.clone(),
        r.note.clone(),
        r.equipment.clone(),
        r.vehicle_type.clone(),
    ]
}

struct Cells<'a> {
    map: HashMap<&'a str, &'a str>,
}

impl<'a> Cells<'a> {
    fn new(headers: &'a [String], row: &'a [String]) -> Self {
        let map = headers
            .iter()
            .zip(row.iter())
            .map(|(h, v)| (h.trim(), v.trim()))
            .collect();
        Cells { map }
    }

    fn get(&self, key: &'static str) -> &'a str {
        self.map.get(key).copied().unwrap_or("")
    }

    fn opt(&self, key: &'static str) -> Option<String> {
        let v = self.get(key);
        (!v.is_empty()).then(|| v.to_string())
    }

    fn required(&self, key: &'static str) -> Result<String, RowError> {
        self.opt(key).ok_or(RowError::Missing(key))
    }

    fn num<T: std::str::FromStr>(&self, key: &'static str) -> Result<Option<T>, RowError> {
        match self.get(key) {
            "" => Ok(None),
            v => v.parse().map(Some).map_err(|_| RowError::Invalid(key)),
        }
    }

    fn time(&self, key: &'static str) -> Result<Option<DateTime<FixedOffset>>, RowError> {
        match self.get(key) {
            "" => Ok(None),
            v => DateTime::parse_from_rfc3339(v).map(Some).map_err(|_| RowError::Invalid(key)),
        }
    }

    fn required_time(&self, key: &'static str) -> Result<DateTime<FixedOffset>, RowError> {
        self.time(key)?.ok_or(RowError::Missing(key))
    }
}

pub fn from_row(headers: &[String], row: &[String]) -> Result<Ride, RowError> {
    let c = Cells::new(headers, row);
    let board_time = c.required_time("board_time")?;
    Ok(Ride {
        id: c.required("id")?,
        person: c.required("person")?,
        board_stop_id: c.get("board_stop_id").to_string(),
        board_stop_name: c.get("board_stop_name").to_string(),
        route_id: c.get("route_id").to_string(),
        route_short_name: c.get("route_short_name").to_string(),
        route_type: c.num("route_type")?,
        headsign: c.get("headsign").to_string(),
        trip_id: c.get("trip_id").to_string(),
        pattern_id: c.num("pattern_id")?,
        board_time,
        alight_stop_id: c.opt("alight_stop_id"),
        alight_stop_name: c.opt("alight_stop_name"),
        alight_time: c.time("alight_time")?,
        board_lat: c.num("board_lat")?,
        board_lon: c.num("board_lon")?,
        alight_lat: c.num("alight_lat")?,
        alight_lon: c.num("alight_lon")?,
        status: RideStatus::parse(c.get("status")).ok_or(RowError::Invalid("status"))?,
        deleted: matches!(c.get("deleted").to_ascii_lowercase().as_str(), "true" | "1"),
        created_at: c.time("created_at")?.unwrap_or(board_time),
        updated_at: c.time("updated_at")?.unwrap_or(board_time),
        app_version: c.get("app_version").to_string(),
        data_version: c.get("data_version").to_string(),
        vehicle: c.get("vehicle").to_string(),
        operator: c.get("operator").to_string(),
        license_plate: c.get("license_plate").to_string(),
        note: c.get("note").to_string(),
        equipment: c.get("equipment").to_string(),
        vehicle_type: c.get("vehicle_type").to_string(),
    })
}

/// První řádek jsou hlavičky; nečitelné řádky se přeskočí a spočítají.
pub fn parse_rows(values: &[Vec<String>]) -> ParsedRows {
    let mut out = ParsedRows { rides: Vec::new(), skipped: 0, row_ids: HashMap::new(), header_ok: true };
    let Some((headers, rows)) = values.split_first() else { return out };
    out.header_ok = headers_valid(headers);
    if !out.header_ok {
        return out;
    }
    let id_col = headers.iter().position(|h| h.trim() == "id");
    for (i, row) in rows.iter().enumerate() {
        if row.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let row_no = i as u32 + 2;
        if let Some(id) = id_col.and_then(|c| row.get(c)).map(|s| s.trim()).filter(|s| !s.is_empty()) {
            out.row_ids.insert(id.to_string(), row_no);
        }
        match from_row(headers, row) {
            Ok(ride) => out.rides.push((row_no, ride)),
            Err(_) => out.skipped += 1,
        }
    }
    out
}

/// Řádky listu `people`: (číslo řádku, e-mail, přezdívka).
pub fn people_rows(values: &[Vec<String>]) -> Vec<(u32, String, String)> {
    values
        .iter()
        .enumerate()
        .skip(1)
        .filter_map(|(i, row)| {
            let email = row.first()?.trim();
            (!email.is_empty()).then(|| {
                let nick = row.get(1).map(|s| s.trim().to_string()).unwrap_or_default();
                (i as u32 + 1, email.to_string(), nick)
            })
        })
        .collect()
}

/// Vytáhne ID tabulky z URL `…/spreadsheets/d/<id>/…` nebo přijme samotné ID.
pub fn parse_sheet_id(input: &str) -> Option<String> {
    let input = input.trim();
    let candidate = match input.split_once("/spreadsheets/d/") {
        Some((_, rest)) => rest.split(['/', '?', '#']).next().unwrap_or(""),
        None => input,
    };
    let valid = candidate.len() >= 25
        && candidate.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    valid.then(|| candidate.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_sheet_id_variants() {
        let id = "1AbC-dEf_123456789012345678901234567890";
        assert_eq!(
            parse_sheet_id(&format!("https://docs.google.com/spreadsheets/d/{id}/edit#gid=0")).as_deref(),
            Some(id)
        );
        assert_eq!(parse_sheet_id(id).as_deref(), Some(id));
        assert_eq!(parse_sheet_id("  https://example.com/x "), None);
        assert_eq!(parse_sheet_id(""), None);
    }
}

#[cfg(test)]
mod row_tests {
    use super::*;
    use crate::ride::tests::sample_ride;

    fn header_row() -> Vec<String> {
        HEADERS.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn row_roundtrip() {
        let r = sample_ride();
        assert_eq!(from_row(&header_row(), &to_row(&r)).unwrap(), r);
    }

    #[test]
    fn headers_len_matches_last_col() {
        assert_eq!(HEADERS.len(), 30);
        assert_eq!(column_letter(HEADERS.len()), LAST_COL);
        assert_eq!(HEADERS[25], "operator");
        assert_eq!(HEADERS[24], "vehicle");
    }

    #[test]
    fn deleted_and_optionals_serialization() {
        let mut r = sample_ride();
        r.deleted = true;
        r.alight_time = None;
        let row = to_row(&r);
        assert_eq!(row[19], "TRUE");
        assert_eq!(row[13], "");
    }

    #[test]
    fn parse_rows_skips_garbage() {
        let mut v = vec![header_row()];
        v.push(to_row(&sample_ride()));
        v.push(vec!["".into(), "x".into()]);
        v.push(vec!["abc".into(), "a@b.cz".into()]);
        let p = parse_rows(&v);
        assert_eq!(p.rides.len(), 1);
        assert_eq!(p.rides[0].0, 2);
        assert_eq!(p.skipped, 2);
    }

    #[test]
    fn parse_rows_by_header_name() {
        let r = sample_ride();
        let row = to_row(&r);
        let mut headers = header_row();
        headers.reverse();
        headers.push("poznamka".into());
        let mut reordered: Vec<String> = row.iter().rev().cloned().collect();
        reordered.push("něco".into());
        let p = parse_rows(&[headers, reordered]);
        assert_eq!(p.skipped, 0);
        assert_eq!(p.rides[0].1, r);
    }

    #[test]
    fn parse_rows_tolerates_short_rows() {
        // Sheets API vynechává prázdné buňky na konci řádku.
        let mut r = sample_ride();
        r.app_version = String::new();
        r.data_version = String::new();
        r.vehicle = String::new();
        r.operator = String::new();
        let mut row = to_row(&r);
        row.truncate(22);
        let p = parse_rows(&[header_row(), row]);
        assert_eq!(p.rides[0].1, r);
    }

    #[test]
    fn people_rows_parse() {
        let v = vec![
            vec!["email".into(), "nickname".into()],
            vec!["tata@gmail.com".into(), "Táta".into()],
            vec!["syn@gmail.com".into()],
        ];
        assert_eq!(
            people_rows(&v),
            vec![(2, "tata@gmail.com".into(), "Táta".into()), (3, "syn@gmail.com".into(), "".into())]
        );
    }
}

#[cfg(test)]
mod column_tests {
    use super::*;

    #[test]
    fn column_letters() {
        assert_eq!(column_letter(1), "A");
        assert_eq!(column_letter(24), "X");
        assert_eq!(column_letter(26), "Z");
        assert_eq!(column_letter(27), "AA");
        assert_eq!(column_letter(53), "BA");
    }
}

#[cfg(test)]
mod robustness_tests {
    use super::*;
    use crate::ride::tests::sample_ride;

    fn header_row() -> Vec<String> {
        HEADERS.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parse_rows_records_ids_of_unparseable_rows() {
        let mut broken = to_row(&sample_ride());
        broken[0] = "zz".into();
        broken[10] = "25.10.2026 8:00".into(); // ručně přepsaný čas
        let p = parse_rows(&[header_row(), to_row(&sample_ride()), broken]);
        assert_eq!(p.skipped, 1);
        assert_eq!(p.row_ids.get("zz"), Some(&3));
        assert_eq!(p.row_ids.get(&sample_ride().id), Some(&2));
    }

    #[test]
    fn header_validation() {
        assert!(parse_rows(&[]).header_ok);
        assert!(parse_rows(&[header_row()]).header_ok);
        // seřazeno i s hlavičkou: první řádek jsou data
        let p = parse_rows(&[to_row(&sample_ride()), header_row()]);
        assert!(!p.header_ok);
    }

    #[test]
    fn headers_present_check() {
        assert!(headers_valid(&header_row()));
        assert!(headers_valid(&[]));
        assert!(!headers_valid(&to_row(&sample_ride())));
    }
}

#[cfg(test)]
mod vehicle_tests {
    use super::*;
    use crate::ride::tests::sample_ride;

    #[test]
    fn old_sheet_without_vehicle_column_parses() {
        // Tabulka založená před přidáním sloupce vehicle.
        let headers: Vec<String> = HEADERS[..24].iter().map(|s| s.to_string()).collect();
        let mut row = to_row(&sample_ride());
        row.truncate(24);
        let p = parse_rows(&[headers, row]);
        assert_eq!(p.rides[0].1.vehicle, "");
    }

    #[test]
    fn vehicle_is_last_column() {
        assert_eq!(to_row(&sample_ride())[24], "8758");
    }
}

#[cfg(test)]
mod plate_tests {
    use super::*;
    use crate::ride::tests::sample_ride;

    #[test]
    fn plate_is_column_aa() {
        assert_eq!(HEADERS[26], "license_plate");
    }

    #[test]
    fn plate_round_trips() {
        let mut r = sample_ride();
        r.license_plate = "1AB 2345".into();
        let headers: Vec<String> = HEADERS.iter().map(|s| s.to_string()).collect();
        let p = parse_rows(&[headers, to_row(&r)]);
        assert_eq!(p.rides[0].1.license_plate, "1AB 2345");
    }

    #[test]
    fn old_sheet_without_plate_column_parses() {
        let headers: Vec<String> = HEADERS[..26].iter().map(|s| s.to_string()).collect();
        let mut row = to_row(&sample_ride());
        row.truncate(26);
        let p = parse_rows(&[headers, row]);
        assert_eq!(p.rides[0].1.license_plate, "");
        assert_eq!(p.rides[0].1.vehicle, "8758");
    }

    #[test]
    fn note_is_column_ab() {
        assert_eq!(HEADERS[27], "note");
        assert_eq!(column_letter(28), "AB");
        assert_eq!(column_letter(HEADERS.len()), LAST_COL);
    }

    #[test]
    fn note_round_trips() {
        let mut r = sample_ride();
        r.note = "plná tramvaj, klimatizace nejela".into();
        let headers: Vec<String> = HEADERS.iter().map(|s| s.to_string()).collect();
        assert_eq!(parse_rows(&[headers, to_row(&r)]).rides[0].1.note, "plná tramvaj, klimatizace nejela");
    }

    #[test]
    fn old_row_without_note() {
        let headers: Vec<String> = HEADERS[..27].iter().map(|s| s.to_string()).collect();
        let mut row = to_row(&sample_ride());
        row.truncate(27);
        let p = parse_rows(&[headers, row]);
        assert_eq!(p.rides[0].1.note, "");
        assert_eq!(p.rides[0].1.license_plate, sample_ride().license_plate);
    }
}

#[cfg(test)]
mod grid_tests {
    use super::*;

    #[test]
    fn grid_needs_extra_column_for_plate() {
        // Nový list Google má 26 sloupců (A–Z); license_plate je 27, note 28, equipment 29,
        // vehicle_type 30.
        assert_eq!(columns_to_append(26, HEADERS.len()), 4);
        assert_eq!(columns_to_append(29, HEADERS.len()), 1);
        assert_eq!(columns_to_append(30, HEADERS.len()), 0);
        assert_eq!(columns_to_append(40, HEADERS.len()), 0);
    }
}

#[cfg(test)]
mod equipment_tests {
    use super::*;
    use crate::ride::tests::sample_ride;

    #[test]
    fn equipment_is_column_ac() {
        assert_eq!(HEADERS[28], "equipment");
        assert_eq!(column_letter(29), "AC");
    }

    #[test]
    fn equipment_round_trips() {
        let mut r = sample_ride();
        r.equipment = "wheelchair,ac,no-usb".into();
        let headers: Vec<String> = HEADERS.iter().map(|s| s.to_string()).collect();
        assert_eq!(parse_rows(&[headers, to_row(&r)]).rides[0].1.equipment, "wheelchair,ac,no-usb");
    }

    #[test]
    fn old_row_without_equipment() {
        let headers: Vec<String> = HEADERS[..28].iter().map(|s| s.to_string()).collect();
        let mut r = sample_ride();
        r.note = "pozn".into();
        let mut row = to_row(&r);
        row.truncate(28);
        let p = parse_rows(&[headers, row]);
        assert_eq!(p.rides[0].1.equipment, "");
        assert_eq!(p.rides[0].1.note, "pozn");
    }
}

#[cfg(test)]
mod vehicle_type_tests {
    use super::*;
    use crate::ride::tests::sample_ride;

    #[test]
    fn vehicle_type_is_column_ad() {
        assert_eq!(HEADERS.len(), 30);
        assert_eq!(HEADERS[29], "vehicle_type");
        assert_eq!(LAST_COL, "AD");
        assert_eq!(column_letter(HEADERS.len()), LAST_COL);
    }

    #[test]
    fn vehicle_type_round_trips() {
        let mut r = sample_ride();
        r.vehicle_type = "Škoda 15T3".into();
        let headers: Vec<String> = HEADERS.iter().map(|s| s.to_string()).collect();
        assert_eq!(parse_rows(&[headers, to_row(&r)]).rides[0].1.vehicle_type, "Škoda 15T3");
    }

    #[test]
    fn old_row_without_vehicle_type() {
        let headers: Vec<String> = HEADERS[..29].iter().map(|s| s.to_string()).collect();
        let mut r = sample_ride();
        r.equipment = "ac".into();
        let mut row = to_row(&r);
        row.truncate(29);
        let p = parse_rows(&[headers, row]);
        assert_eq!(p.rides[0].1.vehicle_type, "");
        assert_eq!(p.rides[0].1.equipment, "ac");
    }
}
