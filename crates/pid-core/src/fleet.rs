//! Vozový park ze seznam-autobusu.cz (#18): typ, rok výroby a SPZ vozu podle dopravce
//! a evidenčního čísla.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::ride::Ride;

/// Soubor `data/vozovy-park.json` sestavený `cargo xtask dist` z `data/vozovy-park.csv`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FleetFile {
    /// Datum stažení dat ze seznam-autobusu.cz (`YYYY-MM-DD`).
    pub downloaded: String,
    pub operators: Vec<FleetOperator>,
    pub vehicles: Vec<FleetVehicle>,
}

/// Dopravce: název přesně jako v GTFS (`sub_agency_name`) a jeho `iddopravce` na webu.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FleetOperator {
    pub gtfs_name: String,
    pub site_id: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FleetVehicle {
    /// Index do [`FleetFile::operators`].
    pub operator: u16,
    pub number: String,
    pub vehicle_type: String,
    pub year: Option<u16>,
    pub plate: String,
}

/// Vozový park s indexy pro vyhledání vozu.
pub struct Fleet {
    file: FleetFile,
    exact: HashMap<(String, String), usize>,
    /// `Some(i)` = číslo má jediný vůz, `None` = víc vozů (nejednoznačné).
    by_number: HashMap<String, Option<usize>>,
}

pub struct FoundVehicle<'a> {
    pub vehicle: &'a FleetVehicle,
    pub operator: &'a FleetOperator,
}

impl Fleet {
    pub fn new(file: FleetFile) -> Self {
        let mut exact = HashMap::new();
        let mut by_number: HashMap<String, Option<usize>> = HashMap::new();
        for (i, v) in file.vehicles.iter().enumerate() {
            let Some(op) = file.operators.get(usize::from(v.operator)) else { continue };
            let number = v.number.trim().to_string();
            exact.insert((op.gtfs_name.trim().to_string(), number.clone()), i);
            by_number.entry(number).and_modify(|e| *e = None).or_insert(Some(i));
        }
        Fleet { file, exact, by_number }
    }

    pub fn downloaded(&self) -> &str {
        &self.file.downloaded
    }

    /// Vůz podle dopravce a čísla; jinak podle samotného čísla, je-li jednoznačné
    /// (subdodávky: dopravce linky nemusí být majitel vozu).
    pub fn find(&self, operator: &str, number: &str) -> Option<FoundVehicle<'_>> {
        let number = number.trim();
        if number.is_empty() {
            return None;
        }
        let i = self
            .exact
            .get(&(operator.trim().to_string(), number.to_string()))
            .copied()
            .or_else(|| self.by_number.get(number).copied().flatten())?;
        let vehicle = &self.file.vehicles[i];
        Some(FoundVehicle { vehicle, operator: &self.file.operators[usize::from(vehicle.operator)] })
    }
}

/// Stránka vozu na seznam-autobusu.cz (jediný nalezený vůz web přesměruje na jeho detail).
pub fn site_url(site_id: u32, number: &str) -> String {
    format!("https://seznam-autobusu.cz/seznam?prov=1&iddopravce={site_id}&ciselnaRada={}", number.trim())
}

/// Co o voze jízdy víme pro zobrazení.
#[derive(Clone, Debug, PartialEq)]
pub struct VehicleInfo {
    pub vehicle_type: String,
    pub year: Option<u16>,
    pub site_url: Option<String>,
}

impl VehicleInfo {
    /// „Škoda 15T3 (2014)“ pro kartu jízdy.
    pub fn short_label(&self) -> String {
        match self.year {
            Some(y) => format!("{} ({y})", self.vehicle_type),
            None => self.vehicle_type.clone(),
        }
    }

    /// „Typ: Škoda 15T3 · výroba 2014“ pro detail jízdy.
    pub fn detail_label(&self) -> String {
        match self.year {
            Some(y) => format!("Typ: {} · výroba {y}", self.vehicle_type),
            None => format!("Typ: {}", self.vehicle_type),
        }
    }
}

/// `2026-12-10` → `10. 12. 2026`; jiný tvar vrátí beze změny.
pub fn date_cs(iso: &str) -> String {
    chrono::NaiveDate::parse_from_str(iso, "%Y-%m-%d").map_or_else(|_| iso.to_string(), |d| d.format("%-d. %-m. %Y").to_string())
}

/// Řádek pod číslem vozu u probíhající jízdy (#27): „Škoda 15T3 (2014) · ♿❄🔌“.
/// Bez typu jen ikony, bez výbavy jen typ, bez obojího `None`.
pub fn running_label(info: Option<&VehicleInfo>, equipment: &str) -> Option<String> {
    let parts: Vec<String> = [info.map(VehicleInfo::short_label), Some(crate::ride::Equipment::from_tokens(equipment).icons())]
        .into_iter()
        .flatten()
        .filter(|p| !p.is_empty())
        .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// Typ (uložený u jízdy, jinak z vozového parku), rok a odkaz (jen z vozového parku).
pub fn vehicle_info(ride: &Ride, fleet: Option<&Fleet>) -> Option<VehicleInfo> {
    if ride.vehicle.trim().is_empty() {
        // Ručně zadaný typ i bez čísla vozu (#38).
        let stored = ride.vehicle_type.trim();
        return (!stored.is_empty()).then(|| VehicleInfo { vehicle_type: stored.to_string(), year: None, site_url: None });
    }
    let found = fleet.and_then(|f| f.find(&ride.operator, &ride.vehicle));
    let stored = ride.vehicle_type.trim();
    let vehicle_type = match (stored, &found) {
        ("", Some(f)) => f.vehicle.vehicle_type.clone(),
        ("", None) => return None,
        (t, _) => t.to_string(),
    };
    Some(VehicleInfo {
        vehicle_type,
        year: found.as_ref().and_then(|f| f.vehicle.year),
        site_url: found.as_ref().map(|f| site_url(f.operator.site_id, &f.vehicle.number)),
    })
}

/// Kopie jízd s doplněným typem z vozového parku tam, kde u jízdy chybí (pro statistiky).
pub fn with_fleet_types(rides: &[Ride], fleet: Option<&Fleet>) -> Vec<Ride> {
    rides
        .iter()
        .map(|r| {
            let mut r = r.clone();
            if r.vehicle_type.trim().is_empty()
                && let Some(found) = fleet.and_then(|f| f.find(&r.operator, &r.vehicle))
            {
                r.vehicle_type = found.vehicle.vehicle_type.clone();
            }
            r
        })
        .collect()
}

#[cfg(test)]
mod tests {

    #[test]
    fn vehicle_info_shows_stored_type_without_number() {
        let mut r = crate::ride::tests::sample_ride();
        r.vehicle = String::new();
        r.vehicle_type = "Tatra T3".into();
        let info = vehicle_info(&r, None).expect("typ bez čísla");
        assert_eq!((info.vehicle_type.as_str(), info.site_url), ("Tatra T3", None));
        r.vehicle_type = String::new();
        assert!(vehicle_info(&r, None).is_none());
    }

    #[test]
    fn running_label_joins_type_and_icons() {
        let info = VehicleInfo { vehicle_type: "Škoda 15T3".into(), year: Some(2014), site_url: None };
        assert_eq!(running_label(Some(&info), "wheelchair,ac,usb").as_deref(), Some("Škoda 15T3 (2014) · ♿❄🔌"));
        assert_eq!(running_label(None, "wheelchair,no-ac").as_deref(), Some("♿"));
        assert_eq!(running_label(Some(&info), "").as_deref(), Some("Škoda 15T3 (2014)"));
        assert_eq!(running_label(None, "no-ac"), None);
    }
    use super::*;
    use crate::ride::tests::sample_ride;

    const DPP: &str = "Dopravní podnik hl. m. Prahy, akciová společnost";
    const ARRIVA: &str = "ARRIVA CITY a.s.";
    const COMETT: &str = "COMETT PLUS, spol. s r.o.";

    fn file() -> FleetFile {
        let op = |n: &str, id| FleetOperator { gtfs_name: n.into(), site_id: id };
        let v = |o, n: &str, t: &str, y, p: &str| FleetVehicle {
            operator: o,
            number: n.into(),
            vehicle_type: t.into(),
            year: Some(y),
            plate: p.into(),
        };
        FleetFile {
            downloaded: "2026-12-10".into(),
            operators: vec![op(DPP, 106), op(ARRIVA, 89), op(COMETT, 261)],
            vehicles: vec![
                v(0, "9301", "Škoda 15T3", 2014, ""),
                v(0, "8775", "SOR NB 12", 2017, "1AB 1111"),
                v(1, "8775", "Iveco Crossway LE CITY 12M NP", 2023, "2BC 2222"),
                v(2, "7488", "ROŠERO - P First FCLLI", 2016, "3CD 3333"),
            ],
        }
    }

    fn fleet() -> Fleet {
        Fleet::new(file())
    }

    fn ride(operator: &str, vehicle: &str, vehicle_type: &str) -> Ride {
        let mut r = sample_ride();
        r.operator = operator.into();
        r.vehicle = vehicle.into();
        r.vehicle_type = vehicle_type.into();
        r
    }

    #[test]
    fn find_exact_operator_and_number() {
        let f = fleet();
        let v = f.find(ARRIVA, "8775").unwrap();
        assert_eq!(v.vehicle.vehicle_type, "Iveco Crossway LE CITY 12M NP");
        assert_eq!(v.operator.site_id, 89);
    }

    #[test]
    fn find_trims_inputs() {
        assert!(fleet().find(" ARRIVA CITY a.s. ", " 8775 ").is_some());
    }

    #[test]
    fn find_falls_back_to_unique_number() {
        let f = fleet();
        let v = f.find("ČSAD Benešov s.r.o.", "7488").unwrap();
        assert_eq!(v.operator.gtfs_name, COMETT);
        assert_eq!(
            site_url(v.operator.site_id, &v.vehicle.number),
            "https://seznam-autobusu.cz/seznam?prov=1&iddopravce=261&ciselnaRada=7488"
        );
    }

    #[test]
    fn find_ambiguous_number_without_operator_match_is_none() {
        assert!(fleet().find("ČSAD Benešov s.r.o.", "8775").is_none());
    }

    #[test]
    fn find_unknown_or_empty_is_none() {
        let f = fleet();
        assert!(f.find("", "").is_none());
        assert!(f.find(ARRIVA, "1").is_none());
    }

    #[test]
    fn vehicle_info_prefers_stored_type_and_adds_year_and_url() {
        let f = fleet();
        let i = vehicle_info(&ride(DPP, "9301", ""), Some(&f)).unwrap();
        assert_eq!(i.vehicle_type, "Škoda 15T3");
        assert_eq!(i.year, Some(2014));
        assert_eq!(
            i.site_url.as_deref(),
            Some("https://seznam-autobusu.cz/seznam?prov=1&iddopravce=106&ciselnaRada=9301")
        );
        let i = vehicle_info(&ride(DPP, "4001", "Tatra T3"), Some(&f)).unwrap();
        assert_eq!((i.vehicle_type.as_str(), i.year, i.site_url), ("Tatra T3", None, None));
        // Bez čísla vozu jen ručně zadaný typ, bez roku a odkazu (#38).
        let i = vehicle_info(&ride(DPP, "", "Tatra T3"), Some(&f)).unwrap();
        assert_eq!((i.vehicle_type.as_str(), i.year, i.site_url), ("Tatra T3", None, None));
        assert!(vehicle_info(&ride(DPP, "9301", ""), None).is_none());
        let i = vehicle_info(&ride(DPP, "9301", "Tatra T3"), None).unwrap();
        assert_eq!(i.vehicle_type, "Tatra T3");
    }

    #[test]
    fn with_fleet_types_fills_only_empty() {
        let f = fleet();
        let out = with_fleet_types(
            &[ride(DPP, "9301", ""), ride(DPP, "9301", "X"), ride(DPP, "4001", "")],
            Some(&f),
        );
        let types: Vec<&str> = out.iter().map(|r| r.vehicle_type.as_str()).collect();
        assert_eq!(types, ["Škoda 15T3", "X", ""]);
    }

    #[test]
    fn labels_for_display() {
        let i = |y| VehicleInfo { vehicle_type: "Škoda 15T3".into(), year: y, site_url: None };
        assert_eq!(i(Some(2014)).short_label(), "Škoda 15T3 (2014)");
        assert_eq!(i(None).short_label(), "Škoda 15T3");
        assert_eq!(i(Some(2014)).detail_label(), "Typ: Škoda 15T3 · výroba 2014");
        assert_eq!(i(None).detail_label(), "Typ: Škoda 15T3");
        assert_eq!(date_cs("2026-12-10"), "10. 12. 2026");
        assert_eq!(date_cs("2026-01-05"), "5. 1. 2026");
        assert_eq!(date_cs("nesmysl"), "nesmysl");
    }

    #[test]
    fn fleet_file_json_roundtrip() {
        let json = serde_json::to_string(&file()).unwrap();
        assert_eq!(serde_json::from_str::<FleetFile>(&json).unwrap(), file());
    }
}
