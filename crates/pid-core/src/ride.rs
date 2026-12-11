//! Model jízdy.

use chrono::{DateTime, FixedOffset};
use crate::fleet::Fleet;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RideStatus {
    InProgress,
    Done,
}

impl RideStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            RideStatus::InProgress => "in_progress",
            RideStatus::Done => "done",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "in_progress" => Some(RideStatus::InProgress),
            "done" => Some(RideStatus::Done),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RouteKind {
    Tram,
    Metro,
    Train,
    Bus,
    Ferry,
    Funicular,
    Trolleybus,
    Other,
}

impl RouteKind {
    pub const ALL: [RouteKind; 8] = [
        RouteKind::Metro,
        RouteKind::Tram,
        RouteKind::Bus,
        RouteKind::Trolleybus,
        RouteKind::Train,
        RouteKind::Funicular,
        RouteKind::Ferry,
        RouteKind::Other,
    ];

    pub fn from_gtfs(t: u16) -> Self {
        match t {
            0 => RouteKind::Tram,
            1 => RouteKind::Metro,
            2 => RouteKind::Train,
            3 => RouteKind::Bus,
            4 => RouteKind::Ferry,
            7 => RouteKind::Funicular,
            11 => RouteKind::Trolleybus,
            _ => RouteKind::Other,
        }
    }

    pub fn to_gtfs(self) -> Option<u16> {
        match self {
            RouteKind::Tram => Some(0),
            RouteKind::Metro => Some(1),
            RouteKind::Train => Some(2),
            RouteKind::Bus => Some(3),
            RouteKind::Ferry => Some(4),
            RouteKind::Funicular => Some(7),
            RouteKind::Trolleybus => Some(11),
            RouteKind::Other => None,
        }
    }

    pub fn label_cs(&self) -> &'static str {
        match self {
            RouteKind::Tram => "Tramvaj",
            RouteKind::Metro => "Metro",
            RouteKind::Train => "Vlak",
            RouteKind::Bus => "Autobus",
            RouteKind::Ferry => "Přívoz",
            RouteKind::Funicular => "Lanovka",
            RouteKind::Trolleybus => "Trolejbus",
            RouteKind::Other => "Jiné",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ride {
    pub id: String,
    pub person: String,
    pub board_stop_id: String,
    pub board_stop_name: String,
    pub route_id: String,
    pub route_short_name: String,
    pub route_type: Option<u16>,
    pub headsign: String,
    pub trip_id: String,
    pub pattern_id: Option<u32>,
    pub board_time: DateTime<FixedOffset>,
    pub alight_stop_id: Option<String>,
    pub alight_stop_name: Option<String>,
    pub alight_time: Option<DateTime<FixedOffset>>,
    pub board_lat: Option<f64>,
    pub board_lon: Option<f64>,
    pub alight_lat: Option<f64>,
    pub alight_lon: Option<f64>,
    pub status: RideStatus,
    pub deleted: bool,
    pub created_at: DateTime<FixedOffset>,
    pub updated_at: DateTime<FixedOffset>,
    pub app_version: String,
    pub data_version: String,
    /// Evidenční číslo vozu (z realtime feedu nebo ručně); prázdné = neznámé.
    #[serde(default)]
    pub vehicle: String,
    /// Dopravce spoje (z jízdního řádu); prázdné = neznámý.
    #[serde(default)]
    pub operator: String,
    /// SPZ vozu (jen ručně); prázdné = neznámá.
    #[serde(default)]
    pub license_plate: String,
    /// Poznámka k jízdě (volný text); prázdná = žádná.
    #[serde(default)]
    pub note: String,
    /// Výbava vozu z realtime feedu jako [`Equipment::to_tokens`]; prázdná = neznámá (#17).
    #[serde(default)]
    pub equipment: String,
    /// Typ vozu ze seznam-autobusu.cz (#18); prázdný = neznámý.
    #[serde(default)]
    pub vehicle_type: String,
}

impl Ride {
    pub fn can_edit(&self, email: &str) -> bool {
        self.person.eq_ignore_ascii_case(email.trim())
    }

    pub fn duration_minutes(&self) -> Option<i64> {
        self.alight_time.map(|a| (a - self.board_time).num_minutes())
    }

    pub fn kind(&self) -> RouteKind {
        self.route_type.map(RouteKind::from_gtfs).unwrap_or(RouteKind::Other)
    }
}

/// Hodnota vozu z dřívějších jízd (#40): nejnovější nesmazaná jízda téhož dopravce a čísla;
/// jinak podle samotného čísla, jen když se na hodnotě shodnou všechny jízdy (subdodávky;
/// různé hodnoty = jiné vozy se stejným číslem).
fn known_value(rides: &[Ride], operator: &str, vehicle: &str, value: impl Fn(&Ride) -> &str) -> Option<String> {
    let vehicle = vehicle.trim();
    if vehicle.is_empty() {
        return None;
    }
    let with_value: Vec<&Ride> =
        rides.iter().filter(|r| !r.deleted && r.vehicle.trim() == vehicle && !value(r).trim().is_empty()).collect();
    if let Some(r) = with_value.iter().filter(|r| r.operator.trim() == operator.trim()).max_by_key(|r| r.board_time) {
        return Some(value(r).trim().to_string());
    }
    let mut values = with_value.iter().map(|r| value(r).trim());
    let first = values.next()?;
    values.all(|v| v == first).then(|| first.to_string())
}

/// SPZ vozu z dřívějších jízd (viz [`known_value`]).
pub fn known_plate(rides: &[Ride], operator: &str, vehicle: &str) -> Option<String> {
    known_value(rides, operator, vehicle, |r| r.license_plate.as_str())
}

/// Typ vozu z dřívějších jízd (#18, viz [`known_value`]).
pub fn known_type(rides: &[Ride], operator: &str, vehicle: &str) -> Option<String> {
    known_value(rides, operator, vehicle, |r| r.vehicle_type.as_str())
}

/// Doplní typ a SPZ vozu (#18). Pořadí zdrojů: vozový park, pak jiné jízdy téhož vozu.
/// `keep_plate` = neprázdná SPZ jízdy je zadaná ručně a nepřepisuje se.
pub fn fill_vehicle_details(ride: &mut Ride, fleet: Option<&Fleet>, all: &[Ride], keep_plate: bool) {
    let others: Vec<Ride> = all.iter().filter(|r| r.id != ride.id).cloned().collect();
    let found = fleet.and_then(|f| f.find(&ride.operator, &ride.vehicle, ride.kind()));
    ride.vehicle_type = found
        .as_ref()
        .map(|f| f.vehicle.vehicle_type.clone())
        .or_else(|| known_type(&others, &ride.operator, &ride.vehicle))
        .unwrap_or_default();
    if keep_plate && !ride.license_plate.trim().is_empty() {
        return;
    }
    ride.license_plate = found
        .as_ref()
        .map(|f| f.vehicle.plate.trim().to_string())
        .filter(|p| !p.is_empty())
        .or_else(|| known_plate(&others, &ride.operator, &ride.vehicle))
        .unwrap_or_default();
}

/// Doplnění z feedu u probíhající jízdy: SPZ i typ, které už jízda má (ručně zadané), zůstanou.
pub fn fill_from_feed(ride: &mut Ride, fleet: Option<&Fleet>, all: &[Ride]) {
    let typed = ride.vehicle_type.trim().to_string();
    fill_vehicle_details(ride, fleet, all, true);
    if !typed.is_empty() {
        ride.vehicle_type = typed;
    }
}

/// Ruční typ vozu z úpravy jízdy (#38). Uloží se, jen když uživatel předvyplněnou hodnotu
/// změnil; prázdný = typ podle vozového parku. Volat až po změně vozu nebo dopravce.
pub fn apply_typed_type(ride: &mut Ride, prefill: &str, input: &str) -> bool {
    let input = input.trim();
    if input == prefill.trim() {
        return false;
    }
    ride.vehicle_type = input.to_string();
    true
}

/// Po změně čísla vozu: výbava, typ a SPZ podle nového vozu, jinak prázdné
/// (původní patřily jinému vozu).
pub fn on_vehicle_changed(ride: &mut Ride, all: &[Ride], fleet: Option<&Fleet>) {
    take_known_equipment(ride, all);
    fill_vehicle_details(ride, fleet, all, false);
}

/// Po změně čísla vozu, když uživatel v téže úpravě zadal SPZ ručně: ta se nepřepisuje.
pub fn on_vehicle_changed_keep_plate(ride: &mut Ride, all: &[Ride], fleet: Option<&Fleet>) {
    take_known_equipment(ride, all);
    fill_vehicle_details(ride, fleet, all, true);
}

/// Nové číslo vozu u jízdy (#18). SPZ se bere jako ruční (nepřepisuje se), když ji uživatel
/// zadal v téže úpravě (`plate_typed`), nebo když jízda dosud žádný vůz neměla: pak SPZ
/// nemůže patřit jinému vozu; totéž platí pro neprázdný typ. Dopravce jízdy musí být už aktuální (podle něj se hledá vůz).
pub fn change_vehicle(ride: &mut Ride, vehicle: &str, plate_typed: bool, all: &[Ride], fleet: Option<&Fleet>) {
    let had_vehicle = !ride.vehicle.trim().is_empty();
    // Jízda dosud bez vozu: zadaný typ nemůže patřit jinému vozu, je ruční (#38).
    let typed_type = (!had_vehicle).then(|| ride.vehicle_type.trim().to_string()).filter(|t| !t.is_empty());
    ride.vehicle = vehicle.trim().to_string();
    if plate_typed || !had_vehicle {
        on_vehicle_changed_keep_plate(ride, all, fleet);
    } else {
        on_vehicle_changed(ride, all, fleet);
    }
    if let Some(t) = typed_type {
        ride.vehicle_type = t;
    }
}

/// Výbava (#17) podle jiných jízd nového vozu, jinak prázdná.
fn take_known_equipment(ride: &mut Ride, all: &[Ride]) {
    ride.equipment = all
        .iter()
        .filter(|r| r.id != ride.id && !r.deleted && !r.equipment.trim().is_empty())
        .filter(|r| !ride.vehicle.trim().is_empty() && r.vehicle.trim() == ride.vehicle.trim())
        .max_by_key(|r| r.board_time)
        .map(|r| r.equipment.trim().to_string())
        .unwrap_or_default();
}

/// Bezbariérovost a výbava vozu (#17); `None` = feed údaj neuvádí.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Equipment {
    pub wheelchair: Option<bool>,
    pub air_conditioned: Option<bool>,
    pub usb_chargers: Option<bool>,
}

/// (token „má“, token „nemá“, ikona, text „má“, text „nemá“) pro wheelchair, AC, USB.
const EQUIPMENT_ITEMS: [(&str, &str, &str, &str, &str); 3] = [
    ("wheelchair", "no-wheelchair", "♿", "bezbariérový", "bez bezbariérového přístupu"),
    ("ac", "no-ac", "❄", "klimatizace", "bez klimatizace"),
    ("usb", "no-usb", "🔌", "USB nabíječky", "bez USB nabíječek"),
];

impl Equipment {
    fn values(&self) -> [Option<bool>; 3] {
        [self.wheelchair, self.air_conditioned, self.usb_chargers]
    }

    fn items(&self) -> impl Iterator<Item = (bool, (&'static str, &'static str, &'static str, &'static str, &'static str))> {
        self.values().into_iter().zip(EQUIPMENT_ITEMS).filter_map(|(v, item)| v.map(|v| (v, item)))
    }

    pub fn is_empty(&self) -> bool {
        *self == Equipment::default()
    }

    /// Text do sloupce tabulky: `wheelchair,ac,no-usb`; neznámé údaje se vynechají.
    pub fn to_tokens(&self) -> String {
        self.items().map(|(v, (yes, no, ..))| if v { yes } else { no }).collect::<Vec<_>>().join(",")
    }

    /// Opak [`Self::to_tokens`]; neznámé tokeny se přeskočí.
    pub fn from_tokens(s: &str) -> Self {
        let mut e = Equipment::default();
        for t in s.split(',').map(str::trim) {
            let field = match t.strip_prefix("no-").unwrap_or(t) {
                "wheelchair" => &mut e.wheelchair,
                "ac" => &mut e.air_conditioned,
                "usb" => &mut e.usb_chargers,
                _ => continue,
            };
            *field = Some(!t.starts_with("no-"));
        }
        e
    }

    /// Ikony jen toho, co vůz má: „♿❄🔌“.
    pub fn icons(&self) -> String {
        self.items().filter(|(v, _)| *v).map(|(_, (_, _, icon, ..))| icon).collect()
    }

    /// Řádky detailu vozu: „♿ bezbariérový“, „❄ bez klimatizace“ …; neznámé se vynechají.
    pub fn lines_cs(&self) -> Vec<String> {
        self.items().map(|(v, (_, _, icon, yes, no))| format!("{icon} {}", if v { yes } else { no })).collect()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use chrono::DateTime;

    pub(crate) fn sample_ride() -> Ride {
        let t = |s: &str| DateTime::parse_from_rfc3339(s).unwrap();
        Ride {
            id: "0b6f3c1e-4d0a-4c39-9a51-6a1f1c0e2b11".into(),
            person: "tata@gmail.com".into(),
            board_stop_id: "U1Z2P".into(),
            board_stop_name: "Náměstí Míru".into(),
            route_id: "L22".into(),
            route_short_name: "22".into(),
            route_type: Some(0),
            headsign: "Nádraží Hostivař".into(),
            trip_id: "22_1_261026".into(),
            pattern_id: Some(3),
            board_time: t("2026-10-26T08:00:00+01:00"),
            alight_stop_id: Some("U3Z1P".into()),
            alight_stop_name: Some("Ruská".into()),
            alight_time: Some(t("2026-10-26T08:05:00+01:00")),
            board_lat: Some(50.0756),
            board_lon: Some(14.4379),
            alight_lat: Some(50.07),
            alight_lon: Some(14.45),
            status: RideStatus::Done,
            deleted: false,
            created_at: t("2026-10-26T08:00:00+01:00"),
            updated_at: t("2026-10-26T08:05:00+01:00"),
            app_version: "0.1.0+a1b2c3d.202610251200".into(),
            data_version: "20261025-202610251200".into(),
            vehicle: "8758".into(),
            operator: "Dopravní podnik hl. m. Prahy, akciová společnost".into(),
            license_plate: String::new(),
            note: String::new(),
            equipment: String::new(),
            vehicle_type: String::new(),
        }
    }

    #[test]
    fn can_edit_only_own() {
        let r = sample_ride();
        assert!(r.can_edit("tata@gmail.com"));
        assert!(r.can_edit("Tata@Gmail.com"));
        assert!(!r.can_edit("syn@gmail.com"));
    }

    #[test]
    fn duration_minutes() {
        let mut r = sample_ride();
        assert_eq!(r.duration_minutes(), Some(5));
        r.alight_time = None;
        assert_eq!(r.duration_minutes(), None);
    }

    #[test]
    fn route_kind_mapping() {
        assert_eq!(RouteKind::from_gtfs(0), RouteKind::Tram);
        assert_eq!(RouteKind::from_gtfs(11), RouteKind::Trolleybus);
        assert_eq!(RouteKind::from_gtfs(99), RouteKind::Other);
        assert_eq!(RouteKind::Train.label_cs(), "Vlak");
    }
}

#[cfg(test)]
mod plate_tests {
    use super::tests::sample_ride;
    use super::*;
    use chrono::DateTime;

    fn ride(id: &str, vehicle: &str, plate: &str, start: &str) -> Ride {
        let mut r = sample_ride();
        r.id = id.into();
        r.vehicle = vehicle.into();
        r.license_plate = plate.into();
        r.board_time = DateTime::parse_from_rfc3339(start).unwrap();
        r
    }

    #[test]
    fn known_plate_takes_newest_for_vehicle() {
        let rides = vec![
            ride("1", "8758", "1AB 1111", "2026-10-01T08:00:00+02:00"),
            ride("2", "8758", "1AB 2345", "2026-10-05T08:00:00+02:00"),
            ride("3", "8758", "", "2026-10-06T08:00:00+02:00"),
            ride("4", "9355", "2CD 0000", "2026-10-07T08:00:00+02:00"),
        ];
        let op = rides[0].operator.clone();
        assert_eq!(known_plate(&rides, &op, " 8758 ").as_deref(), Some("1AB 2345"));
        assert_eq!(known_plate(&rides, &op, "1234"), None);
        assert_eq!(known_plate(&rides, &op, ""), None);
    }

    fn typed(id: &str, operator: &str, vehicle: &str, vehicle_type: &str, start: &str) -> Ride {
        let mut r = ride(id, vehicle, "", start);
        r.operator = operator.into();
        r.vehicle_type = vehicle_type.into();
        r
    }

    #[test]
    fn known_type_prefers_same_operator() {
        let rides = vec![
            typed("1", "DPP", "8758", "Tatra T3", "2026-10-01T08:00:00+02:00"),
            typed("2", "ARRIVA", "8758", "SOR NB 12", "2026-10-05T08:00:00+02:00"),
        ];
        assert_eq!(known_type(&rides, "DPP", "8758").as_deref(), Some("Tatra T3"));
        assert_eq!(known_type(&rides, "ARRIVA", "8758").as_deref(), Some("SOR NB 12"));
    }

    #[test]
    fn known_type_other_operator_only_when_unanimous() {
        let same = vec![
            typed("1", "A", "8758", "SOR NB 12", "2026-10-01T08:00:00+02:00"),
            typed("2", "B", "8758", "SOR NB 12", "2026-10-05T08:00:00+02:00"),
        ];
        assert_eq!(known_type(&same, "C", "8758").as_deref(), Some("SOR NB 12"));
        let differ = vec![
            typed("1", "A", "8758", "Tatra T3", "2026-10-01T08:00:00+02:00"),
            typed("2", "B", "8758", "SOR NB 12", "2026-10-05T08:00:00+02:00"),
        ];
        assert_eq!(known_type(&differ, "C", "8758"), None);
        let mut plated = differ.clone();
        plated[0].license_plate = "1AB 1111".into();
        plated[1].license_plate = "2BC 2222".into();
        assert_eq!(known_plate(&plated, "C", "8758"), None);
        assert_eq!(known_plate(&plated, "B", "8758").as_deref(), Some("2BC 2222"));
    }

    #[test]
    fn known_plate_ignores_deleted() {
        let mut deleted = ride("1", "8758", "1AB 2345", "2026-10-05T08:00:00+02:00");
        deleted.deleted = true;
        let op = deleted.operator.clone();
        assert_eq!(known_plate(&[deleted], &op, "8758"), None);
    }

}

#[cfg(test)]
mod vehicle_change_tests {
    use super::tests::sample_ride;
    use super::*;

    fn ride(id: &str, vehicle: &str, plate: &str) -> Ride {
        let mut r = sample_ride();
        r.id = id.into();
        r.vehicle = vehicle.into();
        r.license_plate = plate.into();
        r
    }

    #[test]
    fn new_vehicle_takes_its_known_plate() {
        let all = vec![ride("1", "9355", "2CD 0000"), ride("2", "8758", "1AB 2345")];
        let mut r = ride("2", "9355", "1AB 2345");
        on_vehicle_changed(&mut r, &all, None);
        assert_eq!(r.license_plate, "2CD 0000");
    }

    #[test]
    fn unknown_new_vehicle_clears_old_plate() {
        let all = vec![ride("2", "8758", "1AB 2345")];
        let mut r = ride("2", "1234", "1AB 2345");
        on_vehicle_changed(&mut r, &all, None);
        assert_eq!(r.license_plate, "");
    }

    #[test]
    fn own_stored_version_is_ignored() {
        // Uložená podoba téže jízdy (stejné číslo vozu) nesmí vrátit SPZ, kterou uživatel právě smazal.
        let all = vec![ride("2", "8758", "1AB 2345")];
        let mut r = ride("2", "8758", "");
        on_vehicle_changed(&mut r, &all, None);
        assert_eq!(r.license_plate, "");
    }

    #[test]
    fn json_without_note_deserializes_empty() {
        let mut v = serde_json::to_value(sample_ride()).unwrap();
        v.as_object_mut().unwrap().remove("note");
        let r: Ride = serde_json::from_value(v).unwrap();
        assert_eq!(r.note, "");
    }
}

#[cfg(test)]
mod equipment_tests {
    use super::*;

    const ALL: Equipment = Equipment { wheelchair: Some(true), air_conditioned: Some(true), usb_chargers: Some(false) };

    #[test]
    fn tokens_round_trip() {
        assert_eq!(ALL.to_tokens(), "wheelchair,ac,no-usb");
        assert_eq!(Equipment::from_tokens("wheelchair,ac,no-usb"), ALL);
        assert_eq!(Equipment::default().to_tokens(), "");
        assert_eq!(Equipment::from_tokens(""), Equipment::default());
        let no = Equipment { wheelchair: Some(false), air_conditioned: Some(false), usb_chargers: Some(true) };
        assert_eq!(no.to_tokens(), "no-wheelchair,no-ac,usb");
        assert_eq!(Equipment::from_tokens(" no-wheelchair , usb ,neznámé"), Equipment { usb_chargers: Some(true), ..no.only_wheelchair() });
    }

    #[test]
    fn icons_only_what_vehicle_has() {
        assert_eq!(ALL.icons(), "♿❄");
        assert_eq!(Equipment::default().icons(), "");
        assert_eq!(Equipment { usb_chargers: Some(true), ..Equipment::default() }.icons(), "🔌");
    }

    #[test]
    fn lines_say_yes_and_no() {
        assert_eq!(ALL.lines_cs(), vec!["♿ bezbariérový", "❄ klimatizace", "🔌 bez USB nabíječek"]);
        let no = Equipment { wheelchair: Some(false), air_conditioned: Some(false), usb_chargers: Some(true) };
        assert_eq!(no.lines_cs(), vec!["♿ bez bezbariérového přístupu", "❄ bez klimatizace", "🔌 USB nabíječky"]);
        assert!(Equipment::default().lines_cs().is_empty());
        assert!(Equipment::default().is_empty());
        assert!(!ALL.is_empty());
    }

    impl Equipment {
        fn only_wheelchair(self) -> Self {
            Equipment { wheelchair: self.wheelchair, ..Equipment::default() }
        }
    }

    fn ride(id: &str, vehicle: &str, equipment: &str, start: &str) -> Ride {
        let mut r = tests::sample_ride();
        r.id = id.into();
        r.vehicle = vehicle.into();
        r.equipment = equipment.into();
        r.board_time = chrono::DateTime::parse_from_rfc3339(start).unwrap();
        r
    }

    #[test]
    fn vehicle_change_takes_known_equipment_or_clears() {
        let all = vec![
            ride("a", "9100", "wheelchair,ac", "2026-11-01T08:00:00+01:00"),
            ride("b", "9100", "wheelchair,ac,usb", "2026-11-02T08:00:00+01:00"),
        ];
        let mut r = ride("c", "9100", "no-wheelchair", "2026-11-03T08:00:00+01:00");
        on_vehicle_changed(&mut r, &all, None);
        assert_eq!(r.equipment, "wheelchair,ac,usb");
        r.vehicle = "1234".into();
        on_vehicle_changed(&mut r, &all, None);
        assert_eq!(r.equipment, "");
    }
}

#[cfg(test)]
mod fleet_fill_tests {
    use super::tests::sample_ride;
    use super::*;
    use crate::fleet::{Fleet, FleetFile, FleetOperator, FleetVehicle};

    const DPP: &str = "Dopravní podnik hl. m. Prahy, akciová společnost";

    fn fleet() -> Fleet {
        let v = |n: &str, t: &str, y, p: &str| FleetVehicle {
            operator: 0,
            number: n.into(),
            vehicle_type: t.into(),
            year: Some(y),
            plate: p.into(),
            state: String::new(),
            car_id: None,
        };
        Fleet::new(FleetFile {
            downloaded: "2026-12-10".into(),
            operators: vec![FleetOperator { gtfs_name: DPP.into(), site_id: 106 }],
            vehicles: vec![v("9301", "Škoda 15T3", 2014, ""), v("8775", "SOR NB 12", 2017, "1AB 1111")],
        })
    }

    fn ride(id: &str, vehicle: &str, plate: &str, vehicle_type: &str) -> Ride {
        let mut r = sample_ride();
        r.id = id.into();
        r.operator = DPP.into();
        r.vehicle = vehicle.into();
        r.license_plate = plate.into();
        r.vehicle_type = vehicle_type.into();
        r
    }

    #[test]
    fn fill_type_and_plate_from_fleet() {
        let mut r = ride("a", "8775", "", "");
        fill_vehicle_details(&mut r, Some(&fleet()), &[], false);
        assert_eq!((r.vehicle_type.as_str(), r.license_plate.as_str()), ("SOR NB 12", "1AB 1111"));
    }

    #[test]
    fn fill_keeps_manual_plate() {
        let mut r = ride("a", "8775", "9ZZ 9999", "");
        fill_vehicle_details(&mut r, Some(&fleet()), &[], true);
        assert_eq!((r.vehicle_type.as_str(), r.license_plate.as_str()), ("SOR NB 12", "9ZZ 9999"));
    }

    #[test]
    fn fill_fleet_beats_history() {
        let all = vec![ride("old", "8775", "OLD 0000", "Karosa")];
        let mut r = ride("a", "8775", "", "");
        fill_vehicle_details(&mut r, Some(&fleet()), &all, false);
        assert_eq!((r.vehicle_type.as_str(), r.license_plate.as_str()), ("SOR NB 12", "1AB 1111"));
    }

    #[test]
    fn fill_without_fleet_uses_history() {
        let all = vec![ride("old", "4001", "1AA 0001", "Tatra T3")];
        let mut r = ride("a", "4001", "", "");
        fill_vehicle_details(&mut r, None, &all, false);
        assert_eq!((r.vehicle_type.as_str(), r.license_plate.as_str()), ("Tatra T3", "1AA 0001"));
    }

    #[test]
    fn fill_history_when_fleet_has_no_plate() {
        // 9301 je ve vozovém parku bez SPZ → SPZ z historie, typ z vozového parku.
        let all = vec![ride("old", "9301", "1AA 0002", "Tatra")];
        let mut r = ride("a", "9301", "", "");
        fill_vehicle_details(&mut r, Some(&fleet()), &all, false);
        assert_eq!((r.vehicle_type.as_str(), r.license_plate.as_str()), ("Škoda 15T3", "1AA 0002"));
    }

    #[test]
    fn fill_unknown_vehicle_clears_type() {
        let mut r = ride("a", "123456", "1AB 1111", "SOR NB 12");
        fill_vehicle_details(&mut r, Some(&fleet()), &[], false);
        assert_eq!((r.vehicle_type.as_str(), r.license_plate.as_str()), ("", ""));
    }

    #[test]
    fn fill_ignores_own_stored_version() {
        let all = vec![ride("a", "4001", "1AA 0001", "Tatra T3")];
        let mut r = ride("a", "4001", "", "");
        fill_vehicle_details(&mut r, None, &all, false);
        assert_eq!((r.vehicle_type.as_str(), r.license_plate.as_str()), ("", ""));
    }

    #[test]
    fn on_vehicle_changed_keep_plate_keeps_typed_plate() {
        let mut r = ride("a", "9301", "4XY 0004", "SOR NB 12");
        on_vehicle_changed_keep_plate(&mut r, &[], Some(&fleet()));
        assert_eq!((r.vehicle_type.as_str(), r.license_plate.as_str()), ("Škoda 15T3", "4XY 0004"));
    }

    #[test]
    fn on_vehicle_changed_takes_fleet_plate() {
        let mut r = ride("a", "8775", "OLD 0000", "Škoda 15T3");
        on_vehicle_changed(&mut r, &[], Some(&fleet()));
        assert_eq!((r.vehicle_type.as_str(), r.license_plate.as_str()), ("SOR NB 12", "1AB 1111"));
    }
}

#[cfg(test)]
mod change_vehicle_tests {
    use super::tests::sample_ride;
    use super::*;
    use crate::fleet::{Fleet, FleetFile, FleetOperator, FleetVehicle};

    fn fleet() -> Fleet {
        Fleet::new(FleetFile {
            downloaded: "2026-12-10".into(),
            operators: vec![
                FleetOperator { gtfs_name: "DPP".into(), site_id: 106 },
                FleetOperator { gtfs_name: "ARRIVA CITY a.s.".into(), site_id: 89 },
            ],
            vehicles: vec![
                FleetVehicle { operator: 0, number: "8775".into(), vehicle_type: "SOR NB 12".into(), year: None, plate: "1AB 1111".into(), state: String::new(), car_id: None },
                FleetVehicle { operator: 1, number: "8775".into(), vehicle_type: "Iveco Crossway".into(), year: None, plate: "2BC 2222".into(), state: String::new(), car_id: None },
            ],
        })
    }

    fn ride(operator: &str, vehicle: &str, plate: &str) -> Ride {
        let mut r = sample_ride();
        r.operator = operator.into();
        r.vehicle = vehicle.into();
        r.license_plate = plate.into();
        r
    }

    #[test]
    fn plate_entered_before_first_vehicle_is_kept() {
        let mut r = ride("DPP", "", "4XY 0004");
        change_vehicle(&mut r, "8775", false, &[], Some(&fleet()));
        assert_eq!((r.vehicle.as_str(), r.vehicle_type.as_str(), r.license_plate.as_str()), ("8775", "SOR NB 12", "4XY 0004"));
    }

    #[test]
    fn plate_of_previous_vehicle_is_replaced() {
        let mut r = ride("DPP", "9999", "OLD 0000");
        change_vehicle(&mut r, " 8775 ", false, &[], Some(&fleet()));
        assert_eq!((r.vehicle.as_str(), r.license_plate.as_str()), ("8775", "1AB 1111"));
    }

    #[test]
    fn plate_typed_in_same_edit_is_kept() {
        let mut r = ride("DPP", "9999", "4XY 0004");
        change_vehicle(&mut r, "8775", true, &[], Some(&fleet()));
        assert_eq!(r.license_plate, "4XY 0004");
    }

    #[test]
    fn lookup_uses_current_operator() {
        let mut r = ride("ARRIVA CITY a.s.", "9999", "");
        change_vehicle(&mut r, "8775", false, &[], Some(&fleet()));
        assert_eq!(r.vehicle_type, "Iveco Crossway");
    }
}

#[cfg(test)]
mod typed_type_tests {
    use super::tests::sample_ride;
    use super::*;
    use crate::fleet::{Fleet, FleetFile, FleetOperator, FleetVehicle};

    fn fleet() -> Fleet {
        Fleet::new(FleetFile {
            downloaded: "2026-12-10".into(),
            operators: vec![FleetOperator { gtfs_name: "DPP".into(), site_id: 106 }],
            vehicles: vec![FleetVehicle { operator: 0, number: "8775".into(), vehicle_type: "SOR NB 12".into(), year: None, plate: "1AB 1111".into(), state: String::new(), car_id: None }],
        })
    }

    fn ride(operator: &str, vehicle: &str, plate: &str) -> Ride {
        let mut r = sample_ride();
        r.operator = operator.into();
        r.vehicle = vehicle.into();
        r.license_plate = plate.into();
        r
    }

    #[test]
    fn untouched_prefill_is_not_stored() {
        let mut r = ride("DPP", "8775", "");
        assert!(!apply_typed_type(&mut r, "SOR NB 12", " SOR NB 12 "));
        assert_eq!(r.vehicle_type, "");
    }

    #[test]
    fn typed_type_survives_vehicle_change_in_same_edit() {
        let mut r = ride("DPP", "9999", "");
        change_vehicle(&mut r, "8775", false, &[], Some(&fleet()));
        assert!(apply_typed_type(&mut r, "", "Škoda 15T"));
        assert_eq!(r.vehicle_type, "Škoda 15T");
    }

    #[test]
    fn cleared_type_falls_back_to_fleet() {
        let mut r = ride("DPP", "8775", "");
        r.vehicle_type = "Ruční".into();
        assert!(apply_typed_type(&mut r, "Ruční", ""));
        assert_eq!(r.vehicle_type, "");
        assert_eq!(crate::fleet::vehicle_info(&r, Some(&fleet())).unwrap().vehicle_type, "SOR NB 12");
    }

    #[test]
    fn feed_fill_keeps_manual_type() {
        let mut r = ride("DPP", "8775", "");
        r.vehicle_type = "Ruční".into();
        fill_from_feed(&mut r, Some(&fleet()), &[]);
        assert_eq!((r.vehicle_type.as_str(), r.license_plate.as_str()), ("Ruční", "1AB 1111"));
    }

    #[test]
    fn typed_type_kept_when_first_vehicle_added_by_hand() {
        let mut r = ride("DPP", "", "");
        r.vehicle_type = "Tatra T3".into();
        change_vehicle(&mut r, "1234", false, &[], Some(&fleet()));
        assert_eq!(r.vehicle_type, "Tatra T3");
    }

    #[test]
    fn type_of_previous_vehicle_is_replaced() {
        let mut r = ride("DPP", "9999", "");
        r.vehicle_type = "Starý typ".into();
        change_vehicle(&mut r, "8775", false, &[], Some(&fleet()));
        assert_eq!(r.vehicle_type, "SOR NB 12");
    }

    #[test]
    fn feed_fill_sets_empty_type() {
        let mut r = ride("DPP", "8775", "");
        fill_from_feed(&mut r, Some(&fleet()), &[]);
        assert_eq!(r.vehicle_type, "SOR NB 12");
    }
}
