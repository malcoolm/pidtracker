//! Vozový park ze seznam-autobusu.cz (#18): typ, rok výroby a SPZ vozu podle dopravce
//! a evidenčního čísla.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::ride::{Ride, RouteKind};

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
    /// Kód stavu ze seznam-autobusu.cz ([`STATE_IN_SERVICE`] = provozní); prázdný u starších dat.
    #[serde(default)]
    pub state: String,
    /// ID vozu na seznam-autobusu.cz (`/vuz/{id}`, #48); chybí u starších dat.
    #[serde(default)]
    pub car_id: Option<u32>,
}

/// Kód stavu „provozní“.
pub const STATE_IN_SERVICE: &str = "zar";

/// Pasuje vůz k druhu jízdy (#48)? Data druh vozu nemají, ale SPZ mají jen autobusy:
/// autobus ↔ se SPZ, tramvaj, trolejbus a metro ↔ bez SPZ; u jiných druhů `None` (nerozhoduje).
fn fits_kind(v: &FleetVehicle, kind: RouteKind) -> Option<bool> {
    let has_plate = !v.plate.trim().is_empty();
    match kind {
        RouteKind::Bus => Some(has_plate),
        RouteKind::Tram | RouteKind::Trolleybus | RouteKind::Metro => Some(!has_plate),
        _ => None,
    }
}

/// Klíč předvolby: pasuje k druhu jízdy, provozní, rok výroby (větší = lepší).
fn preference_key(v: &FleetVehicle, kind: RouteKind) -> (bool, bool, u16) {
    (fits_kind(v, kind).unwrap_or(false), v.state == STATE_IN_SERVICE, v.year.unwrap_or(0))
}

/// Který z vozů se stejným dopravcem a číslem předvolit (#40, #48): pasující k druhu jízdy,
/// pak provozní, pak nejnovější. Shoda na prvním místě = žádný (lepší nic než špatný údaj).
pub fn preferred(candidates: &[&FleetVehicle], kind: RouteKind) -> Option<usize> {
    let best = candidates.iter().map(|v| preference_key(v, kind)).max()?;
    let mut top = candidates.iter().enumerate().filter(|(_, v)| preference_key(v, kind) == best).map(|(i, _)| i);
    let first = top.next();
    if top.next().is_some() { None } else { first }
}

/// Popisek stavu vozu podle legendy seznam-autobusu.cz; neznámý kód beze změny.
pub fn state_label(code: &str) -> &str {
    match code {
        "zar" => "provozní",
        "dilny" => "v dílnách/v opravě",
        "doco" => "dočasně odstaven",
        "ods" => "dlouhodobě odstaven",
        "defod" => "definitivně odstaven",
        "muz" => "historický/muzejní",
        "sluz" => "služební",
        "nzr" => "dosud nezařazen do provozu",
        "zap" => "zapůjčen jinému dopravci",
        "prod" => "prodán/předán jinému dopravci",
        "zrus" => "vyřazen",
        "vrak" => "vyřazen (existuje vrak)",
        "srot" => "sešrotován",
        "nez" => "neznámý",
        other => other,
    }
}

/// Řádek nabídky „Který vůz?“ v úpravě jízdy (#48).
#[derive(Clone, Debug, PartialEq)]
pub struct VehicleChoice {
    pub vehicle_type: String,
    pub plate: String,
    /// „SOR NB 18 (2018) · provozní“; SPZ jen u typu, který se mezi vozy opakuje.
    pub label: String,
    pub selected: bool,
}

/// Stejná SPZ bez ohledu na mezery a velikost písmen.
pub fn same_plate(a: &str, b: &str) -> bool {
    let norm = |p: &str| p.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_uppercase).collect::<String>();
    norm(a) == norm(b)
}

/// Vozový park s indexy pro vyhledání vozu.
pub struct Fleet {
    file: FleetFile,
    /// Všechny vozy téhož dopravce s tímto číslem (předvolba se počítá při hledání podle druhu jízdy).
    exact: HashMap<(String, String), Vec<usize>>,
    /// `Some(i)` = číslo má jediný vůz, `None` = víc vozů (nejednoznačné).
    by_number: HashMap<String, Option<usize>>,
}

#[derive(Clone, Copy)]
pub struct FoundVehicle<'a> {
    pub vehicle: &'a FleetVehicle,
    pub operator: &'a FleetOperator,
}

impl Fleet {
    pub fn new(file: FleetFile) -> Self {
        let mut groups: HashMap<(String, String), Vec<usize>> = HashMap::new();
        let mut by_number: HashMap<String, Option<usize>> = HashMap::new();
        for (i, v) in file.vehicles.iter().enumerate() {
            let Some(op) = file.operators.get(usize::from(v.operator)) else { continue };
            let number = v.number.trim().to_string();
            groups.entry((op.gtfs_name.trim().to_string(), number.clone())).or_default().push(i);
            by_number.entry(number).and_modify(|e| *e = None).or_insert(Some(i));
        }
        Fleet { file, exact: groups, by_number }
    }

    /// Dvojice (dopravce, číslo), u kterých se bez znalosti druhu jízdy nepředvolí žádný vůz.
    pub fn ambiguous(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = self
            .exact
            .iter()
            .filter(|(_, idx)| self.pick(idx, RouteKind::Other).is_none())
            .map(|(k, _)| k.clone())
            .collect();
        out.sort();
        out
    }

    pub fn downloaded(&self) -> &str {
        &self.file.downloaded
    }

    fn found(&self, i: usize) -> FoundVehicle<'_> {
        let vehicle = &self.file.vehicles[i];
        FoundVehicle { vehicle, operator: &self.file.operators[usize::from(vehicle.operator)] }
    }

    fn pick(&self, idx: &[usize], kind: RouteKind) -> Option<usize> {
        let candidates: Vec<&FleetVehicle> = idx.iter().map(|&i| &self.file.vehicles[i]).collect();
        preferred(&candidates, kind).map(|k| idx[k])
    }

    fn group(&self, operator: &str, number: &str) -> Option<&Vec<usize>> {
        self.exact.get(&(operator.trim().to_string(), number.trim().to_string()))
    }

    /// Vůz podle dopravce a čísla (z víc vozů předvolený podle druhu jízdy); jinak podle
    /// samotného čísla, je-li jednoznačné (subdodávky: dopravce linky nemusí být majitel vozu).
    pub fn find(&self, operator: &str, number: &str, kind: RouteKind) -> Option<FoundVehicle<'_>> {
        let number = number.trim();
        if number.is_empty() {
            return None;
        }
        // Nejednoznačná dvojice dopravce + číslo už nehledá podle samotného čísla (to by bylo také nejednoznačné).
        let i = match self.group(operator, number) {
            Some(idx) => self.pick(idx, kind)?,
            None => self.by_number.get(number).copied().flatten()?,
        };
        Some(self.found(i))
    }

    /// Všechny vozy téhož dopravce s tímto číslem v pořadí souboru (bez hledání podle samotného čísla).
    pub fn candidates(&self, operator: &str, number: &str) -> Vec<FoundVehicle<'_>> {
        self.group(operator, number).map(|idx| idx.iter().map(|&i| self.found(i)).collect()).unwrap_or_default()
    }

    /// Vůz z kandidátů podle uloženého typu, při shodném typu podle SPZ (#48).
    fn identify<'a>(candidates: &[FoundVehicle<'a>], vehicle_type: &str, plate: &str) -> Option<FoundVehicle<'a>> {
        let vehicle_type = vehicle_type.trim();
        if vehicle_type.is_empty() {
            return None;
        }
        let same_type: Vec<&FoundVehicle<'a>> = candidates.iter().filter(|c| c.vehicle.vehicle_type.trim() == vehicle_type).collect();
        match same_type.as_slice() {
            [one] => Some(**one),
            [] => None,
            many => many.iter().find(|c| same_plate(&c.vehicle.plate, plate)).map(|c| **c),
        }
    }

    /// Nabídka „Který vůz?“ (#48): vozy téhož dopravce s tímto číslem seřazené podle předvolby
    /// pro druh jízdy; vybraný je vůz podle typu a SPZ z formuláře, jinak předvolený.
    /// Prázdná, když číslu odpovídá nejvýš jeden vůz.
    pub fn choices(&self, operator: &str, number: &str, kind: RouteKind, typed_type: &str, typed_plate: &str) -> Vec<VehicleChoice> {
        let mut candidates = self.candidates(operator, number);
        if candidates.len() < 2 {
            return Vec::new();
        }
        candidates.sort_by_key(|c| std::cmp::Reverse(preference_key(c.vehicle, kind)));
        let selected = Self::identify(&candidates, typed_type, typed_plate).or_else(|| self.find(operator, number, kind));
        let repeated = |t: &str| candidates.iter().filter(|c| c.vehicle.vehicle_type.trim() == t.trim()).count() > 1;
        candidates
            .iter()
            .map(|c| {
                let v = c.vehicle;
                let mut parts = vec![match v.year {
                    Some(y) => format!("{} ({y})", v.vehicle_type.trim()),
                    None => v.vehicle_type.trim().to_string(),
                }];
                if repeated(&v.vehicle_type) && !v.plate.trim().is_empty() {
                    parts.push(v.plate.trim().to_string());
                }
                if !v.state.trim().is_empty() {
                    parts.push(state_label(v.state.trim()).to_string());
                }
                VehicleChoice {
                    vehicle_type: v.vehicle_type.trim().to_string(),
                    plate: v.plate.trim().to_string(),
                    label: parts.join(" · "),
                    selected: selected.is_some_and(|s| std::ptr::eq(s.vehicle, v)),
                }
            })
            .collect()
    }

    /// Vůz jízdy: podle uloženého typu a SPZ (výběr v úpravě jízdy), jinak předvolený.
    pub fn for_ride(&self, ride: &Ride) -> Option<FoundVehicle<'_>> {
        Self::identify(&self.candidates(&ride.operator, &ride.vehicle), &ride.vehicle_type, &ride.license_plate)
            .or_else(|| self.find(&ride.operator, &ride.vehicle, ride.kind()))
    }
}

/// Stránka vozu na seznam-autobusu.cz: podle ID vozu (#48), u starších dat bez ID podle
/// dopravce a čísla (jediný nalezený vůz web přesměruje na jeho detail).
pub fn vehicle_url(operator: &FleetOperator, vehicle: &FleetVehicle) -> String {
    match vehicle.car_id {
        Some(id) => format!("https://seznam-autobusu.cz/vuz/{id}"),
        None => format!(
            "https://seznam-autobusu.cz/seznam?prov=1&iddopravce={}&ciselnaRada={}",
            operator.site_id,
            vehicle.number.trim()
        ),
    }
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
    let found = fleet.and_then(|f| f.for_ride(ride));
    let stored = ride.vehicle_type.trim();
    let vehicle_type = match (stored, &found) {
        ("", Some(f)) => f.vehicle.vehicle_type.clone(),
        ("", None) => return None,
        (t, _) => t.to_string(),
    };
    // Rok jen k typu nalezeného vozu; uložený typ jiného vozu téhož čísla rok nedostane (#40).
    let same_vehicle = found.as_ref().is_some_and(|f| stored.is_empty() || stored == f.vehicle.vehicle_type.trim());
    Some(VehicleInfo {
        vehicle_type,
        year: found.as_ref().filter(|_| same_vehicle).and_then(|f| f.vehicle.year),
        site_url: found.as_ref().map(|f| vehicle_url(f.operator, f.vehicle)),
    })
}

/// Kopie jízd s doplněným typem z vozového parku tam, kde u jízdy chybí (pro statistiky).
pub fn with_fleet_types(rides: &[Ride], fleet: Option<&Fleet>) -> Vec<Ride> {
    rides
        .iter()
        .map(|r| {
            let mut r = r.clone();
            if r.vehicle_type.trim().is_empty()
                && let Some(found) = fleet.and_then(|f| f.find(&r.operator, &r.vehicle, r.kind()))
            {
                r.vehicle_type = found.vehicle.vehicle_type.clone();
            }
            r
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ride::RouteKind;
    use crate::ride::tests::sample_ride;

    #[test]
    fn vehicle_info_shows_stored_type_without_number() {
        let mut r = sample_ride();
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
            state: String::new(),
            car_id: None,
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
        let v = f.find(ARRIVA, "8775", RouteKind::Other).unwrap();
        assert_eq!(v.vehicle.vehicle_type, "Iveco Crossway LE CITY 12M NP");
        assert_eq!(v.operator.site_id, 89);
    }

    #[test]
    fn find_trims_inputs() {
        assert!(fleet().find(" ARRIVA CITY a.s. ", " 8775 ", RouteKind::Other).is_some());
    }

    #[test]
    fn find_falls_back_to_unique_number() {
        let f = fleet();
        let v = f.find("ČSAD Benešov s.r.o.", "7488", RouteKind::Other).unwrap();
        assert_eq!(v.operator.gtfs_name, COMETT);
        assert_eq!(
            vehicle_url(v.operator, v.vehicle),
            "https://seznam-autobusu.cz/seznam?prov=1&iddopravce=261&ciselnaRada=7488"
        );
    }

    #[test]
    fn find_ambiguous_number_without_operator_match_is_none() {
        assert!(fleet().find("ČSAD Benešov s.r.o.", "8775", RouteKind::Other).is_none());
    }

    #[test]
    fn find_unknown_or_empty_is_none() {
        let f = fleet();
        assert!(f.find("", "", RouteKind::Other).is_none());
        assert!(f.find(ARRIVA, "1", RouteKind::Other).is_none());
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

    fn veh(number: &str, vehicle_type: &str, year: Option<u16>, state: &str) -> FleetVehicle {
        FleetVehicle { operator: 0, number: number.into(), vehicle_type: vehicle_type.into(), year, plate: String::new(), state: state.into(), car_id: None }
    }

    #[test]
    fn prefers_in_service_then_newest() {
        // DPP 3031: provozní SOR před Karosou v dílnách, i kdyby byla Karosa novější.
        let a = veh("3031", "Karosa C 734", Some(2026), "dilny");
        let b = veh("3031", "SOR NS 12 electric", Some(2025), "zar");
        assert_eq!(preferred(&[&a, &b], RouteKind::Other), Some(1));
        // Oba provozní: autobus 2011 před metrem 1989.
        let bus = veh("3674", "SOR NB 12", Some(2011), "zar");
        let metro = veh("3674", "81-71M", Some(1989), "zar");
        assert_eq!(preferred(&[&metro, &bus], RouteKind::Other), Some(1));
        assert_eq!(preferred(&[&bus], RouteKind::Other), Some(0));
    }

    #[test]
    fn tie_gives_nothing() {
        let a = veh("05", "Iveco Crossway", Some(2017), "zar");
        let b = veh("05", "Iveco Crossway", Some(2017), "zar");
        assert_eq!(preferred(&[&a, &b], RouteKind::Other), None);
        assert_eq!(preferred(&[], RouteKind::Other), None);
    }

    #[test]
    fn without_state_falls_back_to_year() {
        let a = veh("109", "Ringhoffer", Some(1901), "");
        let b = veh("109", "SOR TNS 18", Some(2022), "");
        assert_eq!(preferred(&[&a, &b], RouteKind::Other), Some(1));
    }

    #[test]
    fn vehicle_url_uses_car_id() {
        let op = FleetOperator { gtfs_name: DPP.into(), site_id: 106 };
        let mut v = veh("9301", "Škoda 15T3", Some(2014), "zar");
        v.car_id = Some(85346);
        assert_eq!(vehicle_url(&op, &v), "https://seznam-autobusu.cz/vuz/85346");
        v.car_id = None;
        assert_eq!(vehicle_url(&op, &v), "https://seznam-autobusu.cz/seznam?prov=1&iddopravce=106&ciselnaRada=9301");
    }

    #[test]
    fn vehicle_without_car_id_deserializes() {
        let v: FleetVehicle =
            serde_json::from_str(r#"{"operator":0,"number":"1","vehicle_type":"T","year":null,"plate":"","state":"zar"}"#).unwrap();
        assert_eq!(v.car_id, None);
    }

    #[test]
    fn vehicle_without_state_deserializes() {
        let v: FleetVehicle =
            serde_json::from_str(r#"{"operator":0,"number":"1","vehicle_type":"T","year":null,"plate":""}"#).unwrap();
        assert_eq!(v.state, "");
    }

    #[test]
    fn find_uses_preferred_and_lists_ambiguous() {
        let mut f = file();
        f.vehicles = vec![
            veh("109", "Ringhoffer", Some(1901), "muz"),
            veh("109", "SOR TNS 18", Some(2022), "zar"),
            veh("05", "Iveco Crossway", Some(2017), "zar"),
            veh("05", "Iveco Crossway", Some(2017), "zar"),
        ];
        let f = Fleet::new(f);
        assert_eq!(f.find(DPP, "109", RouteKind::Other).unwrap().vehicle.vehicle_type, "SOR TNS 18");
        assert!(f.find(DPP, "05", RouteKind::Other).is_none());
        assert_eq!(f.ambiguous(), vec![(DPP.to_string(), "05".to_string())]);
    }

    #[test]
    fn stored_type_of_other_vehicle_gets_no_year() {
        // Starší jízda s typem jiného vozu téhož čísla: rok předvoleného vozu k němu nepatří (#40).
        let mut r = ride(DPP, "8775", "Tatra T3");
        let i = vehicle_info(&r, Some(&fleet())).unwrap();
        assert_eq!((i.vehicle_type.as_str(), i.year), ("Tatra T3", None));
        assert!(i.site_url.is_some());
        r.vehicle_type = "SOR NB 12".into();
        assert_eq!(vehicle_info(&r, Some(&fleet())).unwrap().year, Some(2017));
    }

    fn vp(number: &str, vehicle_type: &str, year: u16, plate: &str, state: &str, car_id: u32) -> FleetVehicle {
        FleetVehicle {
            operator: 0,
            number: number.into(),
            vehicle_type: vehicle_type.into(),
            year: Some(year),
            plate: plate.into(),
            state: state.into(),
            car_id: Some(car_id),
        }
    }

    /// Skutečné skupiny z vozového parku 10. 12. 2026 (DPP a ARRIVA autobusy pod indexem 0).
    fn groups() -> Fleet {
        let mut f = file();
        f.vehicles = vec![
            vp("4117", "Iveco Streetway 12M", 2024, "1AD K300", "dilny", 1),
            vp("4117", "Siemens M1A.1", 1998, "", "zar", 2),
            vp("6892", "SOR NB 18", 2014, "4AK 7166", "zar", 3),
            vp("6892", "ČKD Tatra T3", 1973, "", "dilny", 4),
            vp("5002", "SOR NB 18", 2018, "7AC 3380", "zar", 5),
            vp("5002", "Tatra T1", 1952, "", "muz", 6),
            vp("04", "Iveco Crossway LE CITY 12M", 2017, "1TI 3954", "zar", 7),
            vp("04", "Iveco Crossway LE CITY 12M", 2022, "2TE 2104", "zar", 8),
            vp("9301", "Škoda 15T3", 2014, "", "zar", 9),
        ];
        Fleet::new(f)
    }

    fn kind_ride(vehicle: &str, route_type: Option<u16>, vehicle_type: &str, plate: &str) -> Ride {
        let mut r = ride(DPP, vehicle, vehicle_type);
        r.route_type = route_type;
        r.license_plate = plate.into();
        r
    }

    #[test]
    fn bus_ride_prefers_vehicle_with_plate() {
        let iveco = vp("4117", "Iveco Streetway 12M", 2024, "1AD K300", "dilny", 1);
        let metro = vp("4117", "Siemens M1A.1", 1998, "", "zar", 2);
        assert_eq!(preferred(&[&iveco, &metro], RouteKind::Bus), Some(0));
        assert_eq!(preferred(&[&iveco, &metro], RouteKind::Other), Some(1));
    }

    #[test]
    fn tram_ride_prefers_vehicle_without_plate() {
        let sor = vp("6892", "SOR NB 18", 2014, "4AK 7166", "zar", 3);
        let tatra = vp("6892", "ČKD Tatra T3", 1973, "", "dilny", 4);
        assert_eq!(preferred(&[&sor, &tatra], RouteKind::Tram), Some(1));
        assert_eq!(preferred(&[&sor, &tatra], RouteKind::Bus), Some(0));
    }

    #[test]
    fn same_kind_falls_back_to_state_and_year() {
        let ringhoffer = vp("109", "Ringhoffer série 108-121", 1901, "", "muz", 10);
        let sor = vp("109", "SOR TNS 18", 2022, "", "zar", 11);
        assert_eq!(preferred(&[&ringhoffer, &sor], RouteKind::Trolleybus), Some(1));
    }

    #[test]
    fn find_uses_ride_kind() {
        let f = groups();
        assert_eq!(f.find(DPP, "4117", RouteKind::Bus).unwrap().vehicle.vehicle_type, "Iveco Streetway 12M");
        assert_eq!(f.find(DPP, "6892", RouteKind::Tram).unwrap().vehicle.vehicle_type, "ČKD Tatra T3");
    }

    #[test]
    fn for_ride_identifies_by_type_then_plate() {
        let f = groups();
        let t = "Iveco Crossway LE CITY 12M";
        assert_eq!(f.for_ride(&kind_ride("04", Some(3), t, "1ti3954")).unwrap().vehicle.year, Some(2017));
        assert_eq!(f.for_ride(&kind_ride("04", Some(3), t, "2TE 2104")).unwrap().vehicle.year, Some(2022));
        // Bez SPZ rozhodne předvolba (novější).
        assert_eq!(f.for_ride(&kind_ride("04", Some(3), t, "")).unwrap().vehicle.year, Some(2022));
        assert!(same_plate("7ac3380", "7AC 3380"));
        assert!(!same_plate("7AC 3380", "7AC 3381"));
    }

    #[test]
    fn for_ride_picks_historic_vehicle() {
        let f = groups();
        let i = vehicle_info(&kind_ride("5002", Some(3), "Tatra T1", ""), Some(&f)).unwrap();
        assert_eq!((i.vehicle_type.as_str(), i.year), ("Tatra T1", Some(1952)));
        assert_eq!(i.site_url.as_deref(), Some("https://seznam-autobusu.cz/vuz/6"));
        // Bez uloženého typu autobusová jízda dostane autobus.
        let i = vehicle_info(&kind_ride("5002", Some(3), "", ""), Some(&f)).unwrap();
        assert_eq!((i.vehicle_type.as_str(), i.year), ("SOR NB 18", Some(2018)));
    }

    #[test]
    fn unknown_kind_behaves_like_before() {
        let f = groups();
        let i = vehicle_info(&kind_ride("4117", None, "", ""), Some(&f)).unwrap();
        assert_eq!(i.vehicle_type, "Siemens M1A.1");
    }

    #[test]
    fn stored_type_of_no_candidate_gets_no_year_but_link() {
        let f = groups();
        let i = vehicle_info(&kind_ride("5002", Some(3), "Neznámý typ", ""), Some(&f)).unwrap();
        assert_eq!((i.vehicle_type.as_str(), i.year), ("Neznámý typ", None));
        assert_eq!(i.site_url.as_deref(), Some("https://seznam-autobusu.cz/vuz/5"));
    }

    #[test]
    fn candidates_lists_exact_group_only() {
        assert_eq!(fleet().candidates(DPP, "8775").len(), 1);
        assert!(fleet().candidates("ČSAD Benešov s.r.o.", "7488").is_empty());
        assert_eq!(groups().candidates(DPP, " 5002 ").len(), 2);
    }

    #[test]
    fn with_fleet_types_uses_ride_kind() {
        let f = groups();
        let out = with_fleet_types(&[kind_ride("6892", Some(0), "", "")], Some(&f));
        assert_eq!(out[0].vehicle_type, "ČKD Tatra T3");
    }

    fn labels(choices: &[VehicleChoice]) -> Vec<&str> {
        choices.iter().map(|c| c.label.as_str()).collect()
    }

    #[test]
    fn choices_order_and_labels() {
        let c = groups().choices(DPP, "5002", RouteKind::Bus, "", "");
        assert_eq!(labels(&c), ["SOR NB 18 (2018) · provozní", "Tatra T1 (1952) · historický/muzejní"]);
        assert_eq!(c.iter().map(|c| c.selected).collect::<Vec<_>>(), [true, false]);
        assert_eq!((c[1].vehicle_type.as_str(), c[1].plate.as_str()), ("Tatra T1", ""));
        // Tramvajová jízda: Tatra nahoře a předvolená.
        let c = groups().choices(DPP, "5002", RouteKind::Tram, "", "");
        assert_eq!(labels(&c)[0], "Tatra T1 (1952) · historický/muzejní");
        assert!(c[0].selected);
    }

    #[test]
    fn choices_show_plate_for_repeated_type() {
        let c = groups().choices(DPP, "04", RouteKind::Bus, "", "");
        assert_eq!(
            labels(&c),
            ["Iveco Crossway LE CITY 12M (2022) · 2TE 2104 · provozní", "Iveco Crossway LE CITY 12M (2017) · 1TI 3954 · provozní"]
        );
        // Typ z formuláře a SPZ jiného zápisu vyberou starší vůz.
        let c = groups().choices(DPP, "04", RouteKind::Bus, "Iveco Crossway LE CITY 12M", "1ti 3954");
        assert_eq!(c.iter().map(|c| c.selected).collect::<Vec<_>>(), [false, true]);
    }

    #[test]
    fn choices_select_typed_vehicle() {
        let c = groups().choices(DPP, "5002", RouteKind::Bus, "Tatra T1", "");
        assert_eq!(c.iter().map(|c| c.selected).collect::<Vec<_>>(), [false, true]);
    }

    #[test]
    fn choices_empty_for_single_vehicle() {
        assert!(groups().choices(DPP, "9301", RouteKind::Tram, "", "").is_empty());
        assert!(groups().choices(DPP, "1", RouteKind::Tram, "", "").is_empty());
    }

    #[test]
    fn choice_label_without_year_or_state() {
        let mut f = file();
        f.vehicles = vec![veh("7", "A", None, ""), veh("7", "B", Some(2000), "xyz")];
        let c = Fleet::new(f).choices(DPP, "7", RouteKind::Other, "", "");
        assert_eq!(labels(&c), ["B (2000) · xyz", "A"]);
    }

    #[test]
    fn state_label_known_and_unknown() {
        assert_eq!(state_label("zar"), "provozní");
        assert_eq!(state_label("doco"), "dočasně odstaven");
        assert_eq!(state_label("muz"), "historický/muzejní");
        assert_eq!(state_label("xyz"), "xyz");
    }

    #[test]
    fn same_type_empty_plate_means_vehicle_without_plate() {
        // Prázdná SPZ u jízdy vzniká výběrem vozu bez SPZ (doplnění z feedu SPZ autobusu vyplní),
        // proto u shodného typu vyhraje vůz bez SPZ i u autobusové jízdy.
        let mut f = file();
        f.vehicles = vec![vp("7", "T", 2020, "1AB 1234", "zar", 1), vp("7", "T", 2020, "", "zar", 2)];
        let f = Fleet::new(f);
        assert_eq!(f.for_ride(&kind_ride("7", Some(3), "T", "")).unwrap().vehicle.car_id, Some(2));
        assert_eq!(f.for_ride(&kind_ride("7", Some(3), "T", "1ab1234")).unwrap().vehicle.car_id, Some(1));
    }
}
