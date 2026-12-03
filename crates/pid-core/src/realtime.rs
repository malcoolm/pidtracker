//! Číslo vozu z realtime feedu PID (GTFS-Realtime, vehicle positions).
//!
//! Feed je veřejný (bez API klíče, s CORS). Dekódujeme jen pole, která potřebujeme;
//! ostatní pole protobuf při čtení přeskočí.

use std::collections::HashMap;

use prost::Message;

use crate::ride::Equipment;

pub const VEHICLE_POSITIONS_URL: &str = "https://api.golemio.cz/v2/vehiclepositions/gtfsrt/vehicle_positions.pb";
/// Zpoždění jedoucích spojů (~1,3 MB, bez komprese) – stahovat střídmě.
pub const TRIP_UPDATES_URL: &str = "https://api.golemio.cz/v2/vehiclepositions/gtfsrt/trip_updates.pb";
/// Mimořádnosti (GTFS-RT Alerts).
pub const ALERTS_URL: &str = "https://api.golemio.cz/v2/vehiclepositions/gtfsrt/alerts.pb";

#[derive(Clone, PartialEq, Message)]
pub struct FeedMessage {
    #[prost(message, repeated, tag = "2")]
    pub entity: Vec<FeedEntity>,
}

#[derive(Clone, PartialEq, Message)]
pub struct FeedEntity {
    #[prost(string, tag = "1")]
    pub id: String,
    #[prost(message, optional, tag = "3")]
    pub trip_update: Option<TripUpdate>,
    #[prost(message, optional, tag = "4")]
    pub vehicle: Option<VehiclePosition>,
    #[prost(message, optional, tag = "5")]
    pub alert: Option<Alert>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Alert {
    #[prost(message, repeated, tag = "1")]
    pub active_period: Vec<TimeRange>,
    #[prost(message, repeated, tag = "5")]
    pub informed_entity: Vec<EntitySelector>,
    #[prost(message, optional, tag = "8")]
    pub url: Option<TranslatedString>,
    #[prost(message, optional, tag = "10")]
    pub header_text: Option<TranslatedString>,
    #[prost(message, optional, tag = "11")]
    pub description_text: Option<TranslatedString>,
}

#[derive(Clone, PartialEq, Message)]
pub struct TimeRange {
    #[prost(uint64, optional, tag = "1")]
    pub start: Option<u64>,
    #[prost(uint64, optional, tag = "2")]
    pub end: Option<u64>,
}

#[derive(Clone, PartialEq, Message)]
pub struct EntitySelector {
    #[prost(string, optional, tag = "2")]
    pub route_id: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct TranslatedString {
    #[prost(message, repeated, tag = "1")]
    pub translation: Vec<Translation>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Translation {
    #[prost(string, tag = "1")]
    pub text: String,
    #[prost(string, optional, tag = "2")]
    pub language: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct TripUpdate {
    #[prost(message, optional, tag = "1")]
    pub trip: Option<TripDescriptor>,
    #[prost(message, repeated, tag = "2")]
    pub stop_time_update: Vec<StopTimeUpdate>,
    #[prost(int32, optional, tag = "5")]
    pub delay: Option<i32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct StopTimeUpdate {
    #[prost(uint32, optional, tag = "1")]
    pub stop_sequence: Option<u32>,
    #[prost(message, optional, tag = "2")]
    pub arrival: Option<StopTimeEvent>,
    #[prost(message, optional, tag = "3")]
    pub departure: Option<StopTimeEvent>,
    #[prost(string, optional, tag = "4")]
    pub stop_id: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct StopTimeEvent {
    #[prost(int32, optional, tag = "1")]
    pub delay: Option<i32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct VehiclePosition {
    #[prost(message, optional, tag = "1")]
    pub trip: Option<TripDescriptor>,
    #[prost(message, optional, tag = "2")]
    pub position: Option<Position>,
    #[prost(uint32, optional, tag = "3")]
    pub current_stop_sequence: Option<u32>,
    #[prost(uint64, optional, tag = "5")]
    pub timestamp: Option<u64>,
    #[prost(message, optional, tag = "8")]
    pub vehicle: Option<VehicleDescriptor>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Position {
    #[prost(float, tag = "1")]
    pub latitude: f32,
    #[prost(float, tag = "2")]
    pub longitude: f32,
}

#[derive(Clone, PartialEq, Message)]
pub struct TripDescriptor {
    #[prost(string, optional, tag = "1")]
    pub trip_id: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct VehicleDescriptor {
    #[prost(string, optional, tag = "1")]
    pub id: Option<String>,
    #[prost(string, optional, tag = "2")]
    pub label: Option<String>,
    /// GTFS-RT `WheelchairAccessible`: 2 = bezbariérový, 3 = ne, 0/1 = neuvedeno.
    #[prost(int32, optional, tag = "4")]
    pub wheelchair_accessible: Option<i32>,
    /// Rozšíření Golemia (pole 1003) s výbavou vozu.
    #[prost(message, optional, tag = "1003")]
    pub golemio: Option<GolemioVehicle>,
}

/// Rozšíření Golemia k popisu vozu (ověřeno na živém feedu 2026-12-01, #17).
#[derive(Clone, PartialEq, Message)]
pub struct GolemioVehicle {
    /// JSON `{"airConditioned":true,"usbChargers":false}`; metro a vlaky ho nemají.
    #[prost(string, optional, tag = "2")]
    pub equipment_json: Option<String>,
}

/// Evidenční číslo vozu z popisu vozidla: `label`, jinak přípona `service-<x>-<číslo>`.
fn vehicle_label(v: &VehicleDescriptor) -> Option<String> {
    v.label
        .clone()
        .filter(|l| !l.trim().is_empty())
        // Jen `service-<x>-<číslo vozu>`; `metro-…` (pořadí soupravy) a `train-…` (číslo vlaku) nejsou čísla vozů.
        .or_else(|| {
            v.id.as_deref()
                .filter(|id| id.starts_with("service-"))
                .and_then(|id| id.rsplit('-').next().map(str::to_string))
        })
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Hodnota `true`/`false` klíče z plochého JSON objektu; jinak `None`.
fn json_bool(json: &str, key: &str) -> Option<bool> {
    let rest = json.split(&format!("\"{key}\"")).nth(1)?.trim_start().strip_prefix(':')?.trim_start();
    if rest.starts_with("true") {
        Some(true)
    } else if rest.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

/// (klimatizace, USB nabíječky) z JSON rozšíření Golemia.
pub(crate) fn equipment_from_json(json: &str) -> (Option<bool>, Option<bool>) {
    (json_bool(json, "airConditioned"), json_bool(json, "usbChargers"))
}

/// Bezbariérovost a výbava vozu z popisu vozidla (#17).
fn vehicle_equipment(v: &VehicleDescriptor) -> Equipment {
    let (air_conditioned, usb_chargers) =
        v.golemio.as_ref().and_then(|g| g.equipment_json.as_deref()).map_or((None, None), equipment_from_json);
    let wheelchair = match v.wheelchair_accessible {
        Some(2) => Some(true),
        Some(3) => Some(false),
        _ => None,
    };
    Equipment { wheelchair, air_conditioned, usb_chargers }
}

/// Označení soupravy, která nemá evidenční číslo vozu (#17): `metro-A-1-1` → „metro A, pořadí
/// soupravy 1“, `train-9931` → „vlak č. 9931“. Ostatní → `None`.
pub fn vehicle_ref_cs(vehicle_id: &str) -> Option<String> {
    let mut parts = vehicle_id.split('-');
    match parts.next()? {
        "metro" => {
            let (line, run) = (parts.next().filter(|s| !s.is_empty())?, parts.next().filter(|s| !s.is_empty())?);
            Some(format!("metro {line}, pořadí soupravy {run}"))
        }
        "train" => parts.next().filter(|s| !s.is_empty()).map(|n| format!("vlak č. {n}")),
        _ => None,
    }
}

/// Evidenční číslo vozu, který právě jede spojem `trip_id` (GTFS trip_id ze statických dat).
pub fn vehicle_for_trip(feed: &[u8], trip_id: &str) -> Option<String> {
    if trip_id.is_empty() {
        return None;
    }
    let msg = FeedMessage::decode(feed).ok()?;
    msg.entity.into_iter().find_map(|e| {
        let vp = e.vehicle?;
        if vp.trip?.trip_id.as_deref() != Some(trip_id) {
            return None;
        }
        vehicle_label(&vp.vehicle?)
    })
}

/// Poloha vozu spoje z feedu `vehicle_positions.pb`.
#[derive(Clone, Debug, PartialEq)]
pub struct VehicleFix {
    pub label: Option<String>,
    pub lat: f64,
    pub lon: f64,
    /// Pořadí poslední dosažené zastávky (GTFS `stop_sequence`, u PID 1..n); viz [`place_vehicle`].
    pub stop_sequence: Option<u32>,
    pub timestamp: Option<i64>,
    /// Bezbariérovost a výbava vozu (#17).
    pub equipment: Equipment,
    /// `vehicle.id` z feedu (`service-3-5094`, `metro-A-1-1`, `train-9931`); viz [`vehicle_ref_cs`].
    pub vehicle_id: Option<String>,
}

/// Poloha vozu jedoucího spojem `trip_id`; `None` = spoj ve feedu není nebo nemá polohu.
pub fn vehicle_fix(feed: &[u8], trip_id: &str) -> Option<VehicleFix> {
    if trip_id.is_empty() {
        return None;
    }
    parse_vehicle_fixes(feed).remove(trip_id)
}

/// Polohy všech jedoucích vozů z feedu `vehicle_positions.pb` podle `trip_id` (jedno
/// dekódování pro celou aplikaci). Entity bez polohy se přeskočí; je-li spoj ve feedu
/// víckrát, platí první výskyt s polohou. Neplatný feed → prázdná tabulka.
pub fn parse_vehicle_fixes(feed: &[u8]) -> HashMap<String, VehicleFix> {
    let mut out = HashMap::new();
    let Ok(msg) = FeedMessage::decode(feed) else { return out };
    for e in msg.entity {
        let Some(vp) = e.vehicle else { continue };
        let (Some(trip), Some(pos)) = (vp.trip.and_then(|t| t.trip_id), vp.position) else { continue };
        out.entry(trip).or_insert_with(|| VehicleFix {
            label: vp.vehicle.as_ref().and_then(vehicle_label),
            lat: f64::from(pos.latitude),
            lon: f64::from(pos.longitude),
            stop_sequence: vp.current_stop_sequence,
            timestamp: vp.timestamp.and_then(|t| i64::try_from(t).ok()),
            equipment: vp.vehicle.as_ref().map(vehicle_equipment).unwrap_or_default(),
            vehicle_id: vp.vehicle.and_then(|v| v.id),
        });
    }
    out
}

/// Jak stará smí být sdílená data poloh, než se stáhnou znovu (#14).
pub const POSITIONS_MAX_AGE_MS: f64 = 20_000.0;

/// Stahování běžící déle než tohle se považuje za ztracené (iOS uspí PWA uprostřed požadavku,
/// fetch nemá timeout) a už další stažení neblokuje.
pub const POSITIONS_FETCH_STUCK_MS: f64 = 30_000.0;

/// Má se teď stáhnout feed poloh? Jen když ho aspoň jedna obrazovka potřebuje, stránka je
/// vidět, žádné stahování neběží (`in_flight_ms` = jak dlouho běží; po
/// [`POSITIONS_FETCH_STUCK_MS`] se nebere v úvahu) a data chybí nebo jsou starší než
/// [`POSITIONS_MAX_AGE_MS`]. Záporné časy (posunuté hodiny) se berou jako zastaralé, aby
/// stahování neuvázlo.
pub fn should_fetch_positions(subscribers: u32, hidden: bool, in_flight_ms: Option<f64>, age_ms: Option<f64>) -> bool {
    let fetching = in_flight_ms.is_some_and(|f| (0.0..POSITIONS_FETCH_STUCK_MS).contains(&f));
    subscribers > 0 && !hidden && !fetching && age_ms.is_none_or(|a| !(0.0..POSITIONS_MAX_AGE_MS).contains(&a))
}

/// Jak stará je poloha vozu (#12).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FixFreshness {
    /// Do 2 min: zobrazit normálně.
    Fresh,
    /// 2–10 min: zobrazit zašedle s „poloha před N min“.
    Stale,
    /// Nad 10 min: na trase nezobrazovat.
    Expired,
}

/// Od kolika sekund je poloha zastaralá.
pub const FIX_STALE_S: i64 = 120;
/// Od kolika sekund se poloha nezobrazuje.
pub const FIX_EXPIRED_S: i64 = 600;

/// Stáří polohy podle její časové značky. Bez značky nebo se značkou v budoucnosti
/// (posunuté hodiny) se nedá stáří určit, poloha se bere jako čerstvá.
pub fn fix_freshness(timestamp: Option<i64>, now_ts: i64) -> FixFreshness {
    match timestamp.map(|t| now_ts - t) {
        Some(age) if age > FIX_EXPIRED_S => FixFreshness::Expired,
        Some(age) if age > FIX_STALE_S => FixFreshness::Stale,
        _ => FixFreshness::Fresh,
    }
}

/// Kde na trase vůz je.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VehiclePlace {
    AtStop(usize),
    /// Mezi zastávkami `i` a `i+1`.
    Between(usize),
}

/// Do této vzdálenosti od zastávky je vůz „na zastávce“.
const AT_STOP_M: f64 = 50.0;
/// Dál než tohle od trasy vůz na trase neumisťujeme.
const MAX_OFF_ROUTE_M: f64 = 300.0;

/// Umístí vůz na trasu zadanou souřadnicemi zastávek (lat, lon) v pořadí jízdy.
///
/// `current_stop_sequence` je ve feedu PID **poslední dosažená zastávka**, ne další, jak
/// říká specifikace GTFS-RT: na další zastávku feed přepne až asi 50–100 m před ní
/// (ověřeno 2026-11-27, #8). Vůz je tedy na úseku `seq−1 → seq` (přijíždí) nebo
/// `seq → seq+1` (odjel); který to je, rozhodne GPS. Bez `seq` se hledá nejbližší úsek celé trasy.
pub fn place_vehicle(stops: &[(f64, f64)], fix: &VehicleFix) -> Option<VehiclePlace> {
    let dist = |i: usize| crate::geo::haversine_m(fix.lat, fix.lon, stops[i].0, stops[i].1);
    let last_seg = stops.len().checked_sub(2);
    let i = match fix.stop_sequence.map(|s| s as usize).filter(|s| (1..=stops.len()).contains(s)) {
        Some(seq) => {
            let Some(last_seg) = last_seg else { return Some(VehiclePlace::AtStop(0)) };
            let reached = seq - 1;
            // Feedu věříme, i když je GPS dál od přímkové trasy.
            nearest_segment(stops, fix, reached.saturating_sub(1)..=reached.min(last_seg))?.0
        }
        None => {
            let (i, d) = nearest_segment(stops, fix, 0..=last_seg?)?;
            if d > MAX_OFF_ROUTE_M {
                return None;
            }
            i
        }
    };
    // U zastávky (konec i začátek úseku; vůz může být kousek za ní) = na zastávce.
    Some(if dist(i + 1) <= AT_STOP_M {
        VehiclePlace::AtStop(i + 1)
    } else if dist(i) <= AT_STOP_M {
        VehiclePlace::AtStop(i)
    } else {
        VehiclePlace::Between(i)
    })
}

/// Nejbližší úsek `i → i+1` z rozsahu a vzdálenost vozu od něj (m).
fn nearest_segment(
    stops: &[(f64, f64)],
    fix: &VehicleFix,
    segments: std::ops::RangeInclusive<usize>,
) -> Option<(usize, f64)> {
    let mut best: Option<(usize, f64)> = None;
    for i in segments.filter(|i| i + 1 < stops.len()) {
        let (_, d) = project(stops[i], stops[i + 1], fix);
        if best.is_none_or(|(_, bd)| d < bd) {
            best = Some((i, d));
        }
    }
    best
}

/// Promítnutí polohy vozu na úsečku `a → b`: (podíl úseku 0–1, vzdálenost od úsečky v m).
/// Ekvirektangulární projekce kolem polohy vozu; úsek nulové délky → podíl 0.
fn project(a: (f64, f64), b: (f64, f64), fix: &VehicleFix) -> (f64, f64) {
    let k = 111_320.0;
    let cos = fix.lat.to_radians().cos();
    let xy = |(lat, lon): (f64, f64)| ((lon - fix.lon) * k * cos, (lat - fix.lat) * k);
    let (a, b) = (xy(a), xy(b));
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 { (-(a.0 * dx + a.1 * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    (t, (a.0 + t * dx).hypot(a.1 + t * dy))
}

/// Jakou část úseku `i → i+1` vůz ujel (0–1, #13). Úsek mimo trasu nebo nulové délky → 0.
pub fn segment_progress(stops: &[(f64, f64)], fix: &VehicleFix, i: usize) -> f32 {
    match (stops.get(i), stops.get(i + 1)) {
        (Some(&a), Some(&b)) => project(a, b, fix).0 as f32,
        _ => 0.0,
    }
}

/// Nejkratší jízdní doba úseku pro odhad (#15); chrání před nulovou dobou ve stejné minutě.
pub const MIN_SEGMENT_S: i64 = 30;
/// Od kolika sekund po GPS poloze ukazuje značka odhad (#15).
pub const ESTIMATE_AFTER_S: i64 = 10;
/// Jak dlouho vůz viděný na zastávce nejméně stojí, než ho odhad rozjede (i když už
/// podle jízdního řádu a zpoždění měl odjet; zpožděné vozy GPS vidí na zastávce až po něm).
pub const DWELL_S: i64 = 20;

/// Odhad, kde vůz je v čase `now_ts` (#15): z GPS místa (`place`, `progress` u `Between`) v čase
/// `fix_ts` se posouvá podle jízdních dob mezi zastávkami (`stop_times` = unixové časy zastávek
/// trasy, jízdní řád + zpoždění). Nikdy nejede za další zastávku (podíl úseku nejvýš 1).
/// Na zastávce stojí do odjezdu (nejméně [`DWELL_S`] od GPS polohy), pak se rozjede. Bez `fix_ts` nebo s polohou „z budoucnosti“
/// vrací vstup beze změny.
pub fn estimate_place(place: VehiclePlace, progress: f32, stop_times: &[i64], fix_ts: Option<i64>, now_ts: i64) -> (VehiclePlace, f32) {
    let unchanged = (place, progress);
    let Some(fix_ts) = fix_ts else { return unchanged };
    if now_ts <= fix_ts {
        return unchanged;
    }
    let duration = |i: usize| match (stop_times.get(i), stop_times.get(i + 1)) {
        (Some(a), Some(b)) => Some((b - a).max(MIN_SEGMENT_S)),
        _ => None,
    };
    match place {
        VehiclePlace::Between(i) => match duration(i) {
            Some(d) => (place, (progress + (now_ts - fix_ts) as f32 / d as f32).min(1.0)),
            None => unchanged,
        },
        VehiclePlace::AtStop(i) => {
            let (Some(d), Some(&dep)) = (duration(i), stop_times.get(i)) else { return unchanged };
            let start = (fix_ts + DWELL_S).max(dep);
            if now_ts <= start {
                (place, 0.0)
            } else {
                (VehiclePlace::Between(i), ((now_ts - start) as f32 / d as f32).min(1.0))
            }
        }
    }
}

/// Ukazuje značka odhad (od GPS polohy uplynulo aspoň [`ESTIMATE_AFTER_S`])?
pub fn is_estimate(fix_ts: Option<i64>, now_ts: i64) -> bool {
    fix_ts.is_some_and(|f| now_ts - f >= ESTIMATE_AFTER_S)
}

/// Kolik příštích zastávek ukazuje probíhající jízda (#26).
pub const NEXT_STOPS: usize = 3;

/// Místo vozu „teď“ pro probíhající jízdu (#26), stejně jako značka v detailu spoje: čerstvá
/// poloha s odhadem posunu ([`estimate_place`]), zastaralá tam, kde ji GPS viděla, prošlá
/// (nad 10 min) nebo mimo trasu → `None`. `stop_times` = unixové časy zastávek (jízdní řád + zpoždění).
pub fn place_now(coords: &[(f64, f64)], stop_times: &[i64], fix: Option<&VehicleFix>, now_ts: i64) -> Option<VehiclePlace> {
    let fix = fix?;
    let freshness = fix_freshness(fix.timestamp, now_ts);
    if freshness == FixFreshness::Expired {
        return None;
    }
    let place = place_vehicle(coords, fix)?;
    if freshness != FixFreshness::Fresh {
        return Some(place);
    }
    let progress = match place {
        VehiclePlace::Between(i) => segment_progress(coords, fix, i),
        VehiclePlace::AtStop(_) => 0.0,
    };
    Some(estimate_place(place, progress, stop_times, fix.timestamp, now_ts).0)
}

/// Příští zastávka probíhající jízdy (#26).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NextStop {
    /// Index zastávky na trase.
    pub index: usize,
    /// Vůz na zastávce právě stojí (podle polohy).
    pub here: bool,
}

/// Až `count` příštích zastávek za nástupem `board` (#26). S polohou vozu zastávky před vozem
/// (stojí-li vůz na zastávce za nástupem, je první ona). Bez polohy zastávky, jejichž očekávaný
/// čas (`stop_times`, jízdní řád + zpoždění) ještě nenastal, s tolerancí jako u odjezdů.
pub fn next_stops(place: Option<VehiclePlace>, stop_times: &[i64], board: usize, now_ts: i64, count: usize) -> Vec<NextStop> {
    let first = match place {
        Some(VehiclePlace::AtStop(i)) if i > board => i,
        Some(VehiclePlace::AtStop(i) | VehiclePlace::Between(i)) => (i + 1).max(board + 1),
        None => (board + 1..stop_times.len())
            .find(|&j| stop_times[j] + crate::timetable::query::DEPARTED_GRACE_S >= now_ts)
            .unwrap_or(stop_times.len()),
    };
    (first..stop_times.len())
        .take(count)
        .map(|index| NextStop { index, here: place == Some(VehiclePlace::AtStop(index)) })
        .collect()
}

/// „teď“ / „za 3 min“: za jak dlouho je vůz na zastávce s očekávaným časem `expected_ts` (#26).
pub fn eta_text(expected_ts: i64, now_ts: i64) -> String {
    let minutes = (expected_ts - now_ts) / 60;
    if minutes <= 0 { "teď".to_string() } else { format!("za {minutes} min") }
}

/// Do této vzdálenosti před mou zastávkou vůz „přijíždí“ (#13; do 50 m už je na zastávce).
pub const ARRIVING_M: f64 = 200.0;

/// Kde je vůz vůči mé (nástupní) zastávce.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrivalState {
    /// Kolik zastávek zbývá k mé zastávce (včetně ní).
    StopsAway(usize),
    Arriving,
    AtStop,
    Departed,
}

/// Stav příjezdu vozu na zastávku `board` (index v `stops`).
pub fn arrival_state(stops: &[(f64, f64)], fix: &VehicleFix, place: VehiclePlace, board: usize) -> ArrivalState {
    match place {
        VehiclePlace::AtStop(i) if i == board => ArrivalState::AtStop,
        VehiclePlace::AtStop(i) if i > board => ArrivalState::Departed,
        VehiclePlace::Between(i) if i >= board => ArrivalState::Departed,
        VehiclePlace::Between(i)
            if i + 1 == board
                && stops
                    .get(board)
                    .is_some_and(|&(lat, lon)| crate::geo::haversine_m(fix.lat, fix.lon, lat, lon) <= ARRIVING_M) =>
        {
            ArrivalState::Arriving
        }
        VehiclePlace::AtStop(i) | VehiclePlace::Between(i) => ArrivalState::StopsAway(board - i),
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct TripDelay {
    /// stop_id → zpoždění v sekundách (odjezd, jinak příjezd)
    by_stop: HashMap<String, i32>,
    trip: Option<i32>,
}

/// Zpoždění jedoucích spojů podle GTFS `trip_id`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Delays(HashMap<String, TripDelay>);

impl Delays {
    /// Zpoždění spoje na stanovišti v sekundách (záporné = náskok), `None` = neznámé.
    pub fn at(&self, trip_id: &str, stop_id: &str) -> Option<i32> {
        let t = self.0.get(trip_id)?;
        t.by_stop.get(stop_id).copied().or(t.trip)
    }

    /// Ruční sestavení (testy): (trip_id, stop_id, zpoždění s).
    pub fn from_pairs<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str, i32)>) -> Self {
        let mut out = Delays::default();
        for (trip, stop, delay) in pairs {
            out.0.entry(trip.to_string()).or_default().by_stop.insert(stop.to_string(), delay);
        }
        out
    }
}

/// Dekóduje feed `trip_updates.pb`. Neplatná data → prázdné zpoždění.
pub fn parse_trip_delays(feed: &[u8]) -> Delays {
    let Ok(msg) = FeedMessage::decode(feed) else { return Delays::default() };
    let mut out = Delays::default();
    for tu in msg.entity.into_iter().filter_map(|e| e.trip_update) {
        let Some(trip_id) = tu.trip.and_then(|t| t.trip_id) else { continue };
        let mut td = TripDelay { trip: tu.delay, ..Default::default() };
        for u in tu.stop_time_update {
            let delay = u.departure.and_then(|e| e.delay).or(u.arrival.and_then(|e| e.delay));
            if let (Some(stop), Some(delay)) = (u.stop_id, delay) {
                td.by_stop.insert(stop, delay);
            }
        }
        out.0.insert(trip_id, td);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use prost::Message;

    fn entity(trip: &str, label: Option<&str>, vehicle_id: &str) -> FeedEntity {
        FeedEntity {
            id: format!("{trip}_x"),
            trip_update: None,
            alert: None,
            vehicle: Some(VehiclePosition {
                trip: Some(TripDescriptor { trip_id: Some(trip.into()) }),
                vehicle: Some(VehicleDescriptor { id: Some(vehicle_id.into()), label: label.map(Into::into), ..Default::default() }),
                position: None,
                current_stop_sequence: None,
                timestamp: None,
            }),
        }
    }

    fn feed(entities: Vec<FeedEntity>) -> Vec<u8> {
        FeedMessage { entity: entities }.encode_to_vec()
    }

    #[test]
    fn finds_vehicle_label_for_trip() {
        let bytes = feed(vec![
            entity("244_3216_261024", Some("4189"), "service-3-4189"),
            entity("22_41333_261017", Some("8758"), "service-0-8758"),
        ]);
        assert_eq!(vehicle_for_trip(&bytes, "22_41333_261017").as_deref(), Some("8758"));
    }

    #[test]
    fn falls_back_to_vehicle_id_suffix() {
        let bytes = feed(vec![entity("12_1_261025", None, "service-0-9355")]);
        assert_eq!(vehicle_for_trip(&bytes, "12_1_261025").as_deref(), Some("9355"));
    }

    #[test]
    fn unknown_trip_or_garbage_is_none() {
        let bytes = feed(vec![entity("22_1_1", Some("8758"), "x")]);
        assert_eq!(vehicle_for_trip(&bytes, "9_9_9"), None);
        assert_eq!(vehicle_for_trip(b"\xff\xff garbage", "9_9_9"), None);
        assert_eq!(vehicle_for_trip(&bytes, ""), None);
    }
}

#[cfg(test)]
mod mode_tests {
    use super::*;
    use prost::Message;

    fn one(trip: &str, vehicle_id: &str) -> Vec<u8> {
        FeedMessage {
            entity: vec![FeedEntity {
                id: "x".into(),
                trip_update: None,
                alert: None,
                vehicle: Some(VehiclePosition {
                    trip: Some(TripDescriptor { trip_id: Some(trip.into()) }),
                    vehicle: Some(VehicleDescriptor { id: Some(vehicle_id.into()), label: None, ..Default::default() }),
                    position: None,
                    current_stop_sequence: None,
                    timestamp: None,
                }),
            }],
        }
        .encode_to_vec()
    }

    #[test]
    fn metro_and_train_ids_are_not_vehicle_numbers() {
        // Metro: pořadí soupravy, vlak: číslo vlaku – ani jedno není evidenční číslo vozu.
        assert_eq!(vehicle_for_trip(&one("991_1_1", "metro-A-9-9"), "991_1_1"), None);
        assert_eq!(vehicle_for_trip(&one("1240_9713_1", "train-9713"), "1240_9713_1"), None);
    }
}

#[cfg(test)]
mod delay_tests {
    use super::*;
    use prost::Message;

    fn stu(stop: &str, arrival: Option<i32>, departure: Option<i32>) -> StopTimeUpdate {
        StopTimeUpdate {
            stop_sequence: None,
            arrival: arrival.map(|d| StopTimeEvent { delay: Some(d) }),
            departure: departure.map(|d| StopTimeEvent { delay: Some(d) }),
            stop_id: Some(stop.into()),
        }
    }

    fn feed(trip: &str, updates: Vec<StopTimeUpdate>, trip_delay: Option<i32>) -> Vec<u8> {
        FeedMessage {
            entity: vec![FeedEntity {
                id: "x".into(),
                vehicle: None,
                alert: None,
                trip_update: Some(TripUpdate {
                    trip: Some(TripDescriptor { trip_id: Some(trip.into()) }),
                    stop_time_update: updates,
                    delay: trip_delay,
                }),
            }],
        }
        .encode_to_vec()
    }

    #[test]
    fn delay_from_matching_stop() {
        let d = parse_trip_delays(&feed("T1", vec![stu("U1Z1P", Some(10), Some(20)), stu("U1Z2P", Some(80), Some(90))], None));
        assert_eq!(d.at("T1", "U1Z2P"), Some(90));
    }

    #[test]
    fn arrival_delay_when_no_departure() {
        let d = parse_trip_delays(&feed("T1", vec![stu("U1Z2P", Some(30), None)], None));
        assert_eq!(d.at("T1", "U1Z2P"), Some(30));
    }

    #[test]
    fn trip_level_delay_fallback() {
        let d = parse_trip_delays(&feed("T1", vec![stu("U1Z2P", Some(30), None)], Some(60)));
        assert_eq!(d.at("T1", "XYZ"), Some(60));
    }

    #[test]
    fn unknown_trip_or_garbage() {
        let d = parse_trip_delays(&feed("T1", vec![stu("U1Z2P", Some(30), None)], None));
        assert_eq!(d.at("nope", "U1Z2P"), None);
        assert_eq!(d.at("T1", "XYZ"), None);
        assert_eq!(parse_trip_delays(b"\xff\xff"), Delays::default());
    }
}

#[cfg(test)]
mod place_tests {
    use super::*;
    use prost::Message;

    // Tři zastávky na přímce (poledník), po ~500 m.
    const STOPS: [(f64, f64); 3] = [(50.0, 14.4), (50.0045, 14.4), (50.0090, 14.4)];

    fn fix(lat: f64, lon: f64, seq: Option<u32>) -> VehicleFix {
        VehicleFix { label: None, lat, lon, stop_sequence: seq, timestamp: None, equipment: Equipment::default(), vehicle_id: None }
    }

    #[test]
    fn place_by_stop_sequence() {
        // Feed hlásí poslední dosaženou zastávku (seq 2 = index 1), vůz už odjel → za ní.
        assert_eq!(place_vehicle(&STOPS, &fix(50.00675, 14.4, Some(2))), Some(VehiclePlace::Between(1)));
        // Feed už přepnul na další zastávku, vůz je ~90 m před ní → přijíždí.
        assert_eq!(place_vehicle(&STOPS, &fix(50.0082, 14.4, Some(3))), Some(VehiclePlace::Between(1)));
        // Do 50 m od zastávky = na zastávce, i když feed ještě nepřepnul.
        assert_eq!(place_vehicle(&STOPS, &fix(50.0046, 14.4, Some(2))), Some(VehiclePlace::AtStop(1)));
        assert_eq!(place_vehicle(&STOPS, &fix(50.0088, 14.4, Some(2))), Some(VehiclePlace::AtStop(2)));
        // Začátek a konec trasy.
        assert_eq!(place_vehicle(&STOPS, &fix(50.0, 14.4, Some(1))), Some(VehiclePlace::AtStop(0)));
        assert_eq!(place_vehicle(&STOPS, &fix(50.002, 14.4, Some(1))), Some(VehiclePlace::Between(0)));
        assert_eq!(place_vehicle(&STOPS, &fix(50.0090, 14.4, Some(3))), Some(VehiclePlace::AtStop(2)));
        // Feedu věříme i daleko od přímkové trasy (zakřivený úsek).
        assert_eq!(place_vehicle(&STOPS, &fix(50.00675, 14.41, Some(2))), Some(VehiclePlace::Between(1)));
        // Trasa s jedinou zastávkou.
        assert_eq!(place_vehicle(&STOPS[..1], &fix(50.01, 14.4, Some(1))), Some(VehiclePlace::AtStop(0)));
    }

    /// Hlášení #8: linka 180, feed hlásí Vypich, autobus je 20 s před Břevnovskou.
    #[test]
    fn line_180_after_vypich_is_before_brevnovska() {
        let stops = [(50.075882, 14.345051), (50.079842, 14.347570), (50.085361, 14.364766)]; // Šafránecká, Vypich, Břevnovská
        assert_eq!(place_vehicle(&stops, &fix(50.08426, 14.36133, Some(2))), Some(VehiclePlace::Between(1)));
    }

    #[test]
    fn place_by_gps_projection() {
        assert_eq!(place_vehicle(&STOPS, &fix(50.00225, 14.4003, None)), Some(VehiclePlace::Between(0)));
        // ~20 m od 2. zastávky.
        assert_eq!(place_vehicle(&STOPS, &fix(50.00468, 14.4, None)), Some(VehiclePlace::AtStop(1)));
    }

    #[test]
    fn place_vehicle_far_from_route_is_none() {
        assert_eq!(place_vehicle(&STOPS, &fix(50.00225, 14.4142, None)), None);
        assert_eq!(place_vehicle(&[], &fix(50.0, 14.4, None)), None);
    }

    #[test]
    fn vehicle_fix_reads_position() {
        let mk = |trip: &str| FeedEntity {
            id: "x".into(),
            trip_update: None,
            alert: None,
            vehicle: Some(VehiclePosition {
                trip: Some(TripDescriptor { trip_id: Some(trip.into()) }),
                vehicle: Some(VehicleDescriptor { id: Some("service-0-8758".into()), label: Some("8758".into()), ..Default::default() }),
                position: Some(Position { latitude: 50.5, longitude: 14.25 }),
                current_stop_sequence: Some(5),
                timestamp: Some(1_700_000_000),
            }),
        };
        let bytes = FeedMessage { entity: vec![mk("A"), mk("B")] }.encode_to_vec();
        assert_eq!(
            vehicle_fix(&bytes, "B"),
            Some(VehicleFix {
                label: Some("8758".into()),
                lat: 50.5,
                lon: 14.25,
                stop_sequence: Some(5),
                timestamp: Some(1_700_000_000),
                equipment: Equipment::default(),
                vehicle_id: Some("service-0-8758".into())
            })
        );
        assert_eq!(vehicle_fix(&bytes, "nope"), None);
    }
}

#[cfg(test)]
mod store_tests {
    use super::*;
    use prost::Message;

    fn ent(trip: &str, label: &str, pos: Option<(f32, f32)>, seq: Option<u32>) -> FeedEntity {
        FeedEntity {
            id: format!("{trip}_{label}"),
            trip_update: None,
            alert: None,
            vehicle: Some(VehiclePosition {
                trip: Some(TripDescriptor { trip_id: Some(trip.into()) }),
                vehicle: Some(VehicleDescriptor { id: Some(format!("service-0-{label}")), label: Some(label.into()), ..Default::default() }),
                position: pos.map(|(latitude, longitude)| Position { latitude, longitude }),
                current_stop_sequence: seq,
                timestamp: Some(1_800_000_000),
            }),
        }
    }

    fn feed(entities: Vec<FeedEntity>) -> Vec<u8> {
        FeedMessage { entity: entities }.encode_to_vec()
    }

    #[test]
    fn parse_fixes_maps_trips_with_position() {
        let bytes = feed(vec![
            ent("22_1_1", "8758", Some((50.5, 14.25)), Some(7)),
            ent("180_2_2", "4189", Some((50.0, 14.5)), None),
            ent("9_3_3", "9322", None, None),
        ]);
        let fixes = parse_vehicle_fixes(&bytes);
        assert_eq!(fixes.len(), 2);
        let f = &fixes["22_1_1"];
        assert_eq!(f.label.as_deref(), Some("8758"));
        assert_eq!(f.lat, 50.5);
        assert_eq!(f.stop_sequence, Some(7));
        assert_eq!(fixes["180_2_2"].label.as_deref(), Some("4189"));
    }

    #[test]
    fn parse_fixes_first_duplicate_wins() {
        let bytes = feed(vec![ent("22_1_1", "1", Some((50.0, 14.0)), None), ent("22_1_1", "2", Some((50.0, 14.0)), None)]);
        assert_eq!(parse_vehicle_fixes(&bytes)["22_1_1"].label.as_deref(), Some("1"));
    }

    #[test]
    fn parse_fixes_garbage_is_empty() {
        assert!(parse_vehicle_fixes(b"\xff\xff").is_empty());
    }

    #[test]
    fn should_fetch_rules() {
        assert!(!should_fetch_positions(0, false, None, None));
        assert!(!should_fetch_positions(1, true, None, None));
        assert!(!should_fetch_positions(1, false, Some(1_000.0), None));
        assert!(should_fetch_positions(1, false, None, None));
        assert!(!should_fetch_positions(1, false, None, Some(5_000.0)));
        assert!(should_fetch_positions(2, false, None, Some(20_000.0)));
        assert!(should_fetch_positions(1, false, None, Some(-1.0)));
    }

    #[test]
    fn stuck_fetch_does_not_block_forever() {
        // Stahování, které se do 30 s nedokončilo (uspaný iOS, špatná síť), už neblokuje.
        assert!(!should_fetch_positions(1, false, Some(29_000.0), Some(60_000.0)));
        assert!(should_fetch_positions(1, false, Some(30_000.0), Some(60_000.0)));
        assert!(should_fetch_positions(1, false, Some(-5.0), Some(60_000.0)));
    }
}

#[cfg(test)]
mod freshness_tests {
    use super::*;

    #[test]
    fn fresh_up_to_two_minutes() {
        assert_eq!(fix_freshness(Some(1_000), 1_000), FixFreshness::Fresh);
        assert_eq!(fix_freshness(Some(1_000), 1_060), FixFreshness::Fresh);
        assert_eq!(fix_freshness(Some(1_000), 1_120), FixFreshness::Fresh);
    }

    #[test]
    fn stale_after_two_minutes() {
        assert_eq!(fix_freshness(Some(1_000), 1_121), FixFreshness::Stale);
        assert_eq!(fix_freshness(Some(1_000), 1_600), FixFreshness::Stale);
    }

    #[test]
    fn expired_after_ten_minutes() {
        assert_eq!(fix_freshness(Some(1_000), 1_601), FixFreshness::Expired);
    }

    #[test]
    fn unknown_or_future_timestamp_is_fresh() {
        assert_eq!(fix_freshness(None, 1_000), FixFreshness::Fresh);
        assert_eq!(fix_freshness(Some(2_000), 1_000), FixFreshness::Fresh);
    }
}

#[cfg(test)]
mod arrival_tests {
    use super::*;

    /// 4 zastávky po ~500 m na sever.
    const STEP: f64 = 500.0 / 111_320.0;
    fn route() -> Vec<(f64, f64)> {
        (0..4).map(|i| (50.0 + i as f64 * STEP, 14.4)).collect()
    }
    fn fix_at(lat: f64) -> VehicleFix {
        VehicleFix { label: Some("1956".into()), lat, lon: 14.4, stop_sequence: None, timestamp: None, equipment: Equipment::default(), vehicle_id: None }
    }

    #[test]
    fn progress_half_way() {
        let r = route();
        let p = segment_progress(&r, &fix_at(50.0 + 1.5 * STEP), 1);
        assert!((p - 0.5).abs() < 0.05, "{p}");
    }

    #[test]
    fn progress_zero_length_segment() {
        let r = vec![(50.0, 14.4), (50.0, 14.4)];
        let p = segment_progress(&r, &fix_at(50.001), 0);
        assert_eq!(p, 0.0);
        assert_eq!(segment_progress(&r, &fix_at(50.0), 5), 0.0);
    }

    #[test]
    fn state_stops_away() {
        let r = route();
        assert_eq!(arrival_state(&r, &fix_at(50.0 + 0.5 * STEP), VehiclePlace::Between(0), 2), ArrivalState::StopsAway(2));
    }

    #[test]
    fn state_arriving() {
        let r = route();
        let before = |m: f64| fix_at(50.0 + 2.0 * STEP - m / 111_320.0);
        assert_eq!(arrival_state(&r, &before(150.0), VehiclePlace::Between(1), 2), ArrivalState::Arriving);
        assert_eq!(arrival_state(&r, &before(300.0), VehiclePlace::Between(1), 2), ArrivalState::StopsAway(1));
    }

    #[test]
    fn state_at_stop() {
        let r = route();
        assert_eq!(arrival_state(&r, &fix_at(50.0 + 2.0 * STEP), VehiclePlace::AtStop(2), 2), ArrivalState::AtStop);
    }

    #[test]
    fn state_departed() {
        let r = route();
        assert_eq!(arrival_state(&r, &fix_at(50.0 + 2.5 * STEP), VehiclePlace::Between(2), 2), ArrivalState::Departed);
        assert_eq!(arrival_state(&r, &fix_at(50.0 + 3.0 * STEP), VehiclePlace::AtStop(3), 2), ArrivalState::Departed);
    }

    #[test]
    fn state_board_first() {
        let r = route();
        assert_eq!(arrival_state(&r, &fix_at(50.0), VehiclePlace::AtStop(0), 0), ArrivalState::AtStop);
        assert_eq!(arrival_state(&r, &fix_at(50.0 + 0.5 * STEP), VehiclePlace::Between(0), 0), ArrivalState::Departed);
    }
}

#[cfg(test)]
mod estimate_tests {
    use super::*;

    const FIX: i64 = 1_000;
    /// Časy zastávek: 0, 120, 240, 300 s od FIX.
    fn times() -> Vec<i64> {
        [0, 120, 240, 300].iter().map(|t| FIX + t).collect()
    }

    #[test]
    fn between_moves_with_time() {
        let (pl, p) = estimate_place(VehiclePlace::Between(0), 0.25, &times(), Some(FIX), FIX + 60);
        assert_eq!(pl, VehiclePlace::Between(0));
        assert!((p - 0.75).abs() < 0.01, "{p}");
    }

    #[test]
    fn between_capped_at_next_stop() {
        let (pl, p) = estimate_place(VehiclePlace::Between(0), 0.25, &times(), Some(FIX), FIX + 600);
        assert_eq!((pl, p), (VehiclePlace::Between(0), 1.0));
    }

    #[test]
    fn at_stop_waits_for_departure() {
        let t1 = FIX + 120;
        let r = estimate_place(VehiclePlace::AtStop(1), 0.0, &times(), Some(t1 - 30), t1 - 10);
        assert_eq!(r, (VehiclePlace::AtStop(1), 0.0));
        let (pl, p) = estimate_place(VehiclePlace::AtStop(1), 0.0, &times(), Some(t1 - 30), t1 + 60);
        assert_eq!(pl, VehiclePlace::Between(1));
        assert!((p - 0.5).abs() < 0.01, "{p}");
    }

    #[test]
    fn at_stop_dwells_even_after_departure_time() {
        // Vůz zpožděný: GPS ho vidí na zastávce až po čase odjezdu. Nesmí se „rozjet“ hned,
        // nejdřív stojí aspoň DWELL_S od GPS polohy.
        let t1 = FIX + 120;
        let fix = t1 + 30;
        let r = estimate_place(VehiclePlace::AtStop(1), 0.0, &times(), Some(fix), fix + 5);
        assert_eq!(r, (VehiclePlace::AtStop(1), 0.0));
        let r = estimate_place(VehiclePlace::AtStop(1), 0.0, &times(), Some(fix), fix + DWELL_S);
        assert_eq!(r, (VehiclePlace::AtStop(1), 0.0));
        let (pl, _) = estimate_place(VehiclePlace::AtStop(1), 0.0, &times(), Some(fix), fix + DWELL_S + 30);
        assert_eq!(pl, VehiclePlace::Between(1));
    }

    #[test]
    fn last_stop_stays() {
        let r = estimate_place(VehiclePlace::AtStop(3), 0.0, &times(), Some(FIX), FIX + 900);
        assert_eq!(r, (VehiclePlace::AtStop(3), 0.0));
    }

    #[test]
    fn min_segment_duration() {
        // Nulová (i záporná) jízdní doba úseku se bere jako 30 s.
        let same = [FIX, FIX, FIX - 60];
        let (_, p) = estimate_place(VehiclePlace::Between(0), 0.0, &same, Some(FIX), FIX + 15);
        assert!((p - 0.5).abs() < 0.01, "{p}");
        let (_, p) = estimate_place(VehiclePlace::Between(1), 0.0, &same, Some(FIX), FIX + 15);
        assert!((p - 0.5).abs() < 0.01, "{p}");
    }

    #[test]
    fn no_timestamp_or_future_fix() {
        let r = estimate_place(VehiclePlace::Between(0), 0.25, &times(), None, FIX + 60);
        assert_eq!(r, (VehiclePlace::Between(0), 0.25));
        let r = estimate_place(VehiclePlace::Between(0), 0.25, &times(), Some(FIX + 100), FIX);
        assert_eq!(r, (VehiclePlace::Between(0), 0.25));
    }

    #[test]
    fn estimate_flag() {
        assert!(!is_estimate(Some(100), 109));
        assert!(is_estimate(Some(100), 110));
        assert!(!is_estimate(None, 500));
    }
}

#[cfg(test)]
mod equipment_tests {
    use super::*;
    use crate::ride::Equipment;
    use prost::Message;

    fn feed_with(desc: VehicleDescriptor) -> Vec<u8> {
        let e = FeedEntity {
            id: "x".into(),
            trip_update: None,
            alert: None,
            vehicle: Some(VehiclePosition {
                trip: Some(TripDescriptor { trip_id: Some("T".into()) }),
                vehicle: Some(desc),
                position: Some(Position { latitude: 50.0, longitude: 14.0 }),
                current_stop_sequence: None,
                timestamp: None,
            }),
        };
        FeedMessage { entity: vec![e] }.encode_to_vec()
    }

    fn golemio(json: &str) -> Option<GolemioVehicle> {
        Some(GolemioVehicle { equipment_json: Some(json.into()) })
    }

    #[test]
    fn reads_wheelchair_and_golemio_equipment() {
        let bytes = feed_with(VehicleDescriptor {
            id: Some("service-3-5094".into()),
            label: Some("5094".into()),
            wheelchair_accessible: Some(2),
            golemio: golemio(r#"{"airConditioned":true,"usbChargers":false}"#),
        });
        let f = vehicle_fix(&bytes, "T").unwrap();
        assert_eq!(f.equipment, Equipment { wheelchair: Some(true), air_conditioned: Some(true), usb_chargers: Some(false) });
        assert_eq!(f.vehicle_id.as_deref(), Some("service-3-5094"));
    }

    #[test]
    fn inaccessible_and_missing_extension() {
        let bytes = feed_with(VehicleDescriptor {
            id: Some("train-9931".into()),
            label: None,
            wheelchair_accessible: Some(3),
            golemio: None,
        });
        let f = vehicle_fix(&bytes, "T").unwrap();
        assert_eq!(f.equipment, Equipment { wheelchair: Some(false), ..Equipment::default() });
        // 0 = NO_VALUE, 1 = UNKNOWN → neznámé; poškozený JSON → neznámé.
        let bytes = feed_with(VehicleDescriptor {
            id: None,
            label: None,
            wheelchair_accessible: Some(1),
            golemio: golemio("{nesmysl"),
        });
        assert!(vehicle_fix(&bytes, "T").unwrap().equipment.is_empty());
    }

    #[test]
    fn json_with_spaces() {
        assert_eq!(
            equipment_from_json(r#"{ "airConditioned" : false, "usbChargers": true }"#),
            (Some(false), Some(true))
        );
    }

    #[test]
    fn metro_and_train_reference() {
        assert_eq!(vehicle_ref_cs("metro-A-1-1").as_deref(), Some("metro A, pořadí soupravy 1"));
        assert_eq!(vehicle_ref_cs("metro-C-20-20").as_deref(), Some("metro C, pořadí soupravy 20"));
        assert_eq!(vehicle_ref_cs("train-9931").as_deref(), Some("vlak č. 9931"));
        assert_eq!(vehicle_ref_cs("service-3-5094"), None);
        assert_eq!(vehicle_ref_cs("metro-"), None);
    }
}

#[cfg(test)]
mod next_stop_tests {
    use super::*;

    /// Pět zastávek po 2 min od času 1000.
    const TIMES: [i64; 5] = [1000, 1120, 1240, 1360, 1480];

    fn idx(v: Vec<NextStop>) -> Vec<usize> {
        v.into_iter().map(|s| s.index).collect()
    }

    #[test]
    fn between_stops_lists_stops_ahead() {
        let v = next_stops(Some(VehiclePlace::Between(1)), &TIMES, 0, 1150, 3);
        assert_eq!(idx(v), vec![2, 3, 4]);
    }

    #[test]
    fn at_stop_after_boarding_is_first_and_here() {
        let v = next_stops(Some(VehiclePlace::AtStop(2)), &TIMES, 0, 1240, 3);
        assert_eq!(v[0], NextStop { index: 2, here: true });
        assert_eq!(idx(v), vec![2, 3, 4]);
    }

    #[test]
    fn at_boarding_stop_or_before_starts_after_it() {
        assert_eq!(idx(next_stops(Some(VehiclePlace::AtStop(1)), &TIMES, 1, 1120, 3)), vec![2, 3, 4]);
        assert_eq!(idx(next_stops(Some(VehiclePlace::Between(0)), &TIMES, 1, 1100, 3)), vec![2, 3, 4]);
    }

    #[test]
    fn near_terminal_lists_only_remaining() {
        assert_eq!(idx(next_stops(Some(VehiclePlace::Between(2)), &TIMES, 0, 1300, 3)), vec![3, 4]);
        assert_eq!(idx(next_stops(Some(VehiclePlace::AtStop(4)), &TIMES, 0, 1480, 3)), vec![4]);
    }

    #[test]
    fn without_position_uses_expected_times() {
        // 1250: zastávka 2 (1240) je v toleranci odjezdu, 3 a 4 přijdou.
        assert_eq!(idx(next_stops(None, &TIMES, 0, 1250, 3)), vec![2, 3, 4]);
        assert_eq!(idx(next_stops(None, &TIMES, 0, 1300, 3)), vec![3, 4]);
        // Po konečné nic.
        assert!(next_stops(None, &TIMES, 0, 2000, 3).is_empty());
        // Před odjezdem z nástupu: zastávky za nástupem.
        assert_eq!(idx(next_stops(None, &TIMES, 0, 900, 3)), vec![1, 2, 3]);
    }

    #[test]
    fn eta() {
        assert_eq!(eta_text(1000, 1000), "teď");
        assert_eq!(eta_text(1059, 1000), "teď");
        assert_eq!(eta_text(1000, 1100), "teď");
        assert_eq!(eta_text(1180, 1000), "za 3 min");
    }

    #[test]
    fn place_now_ignores_expired_fix() {
        let coords = [(50.0, 14.4), (50.01, 14.4)];
        let fix = VehicleFix {
            label: None,
            lat: 50.0,
            lon: 14.4,
            stop_sequence: None,
            timestamp: Some(0),
            equipment: Equipment::default(),
            vehicle_id: None,
        };
        assert_eq!(place_now(&coords, &[0, 120], Some(&fix), 5), Some(VehiclePlace::AtStop(0)));
        assert_eq!(place_now(&coords, &[0, 120], Some(&fix), 3600), None);
        assert_eq!(place_now(&coords, &[0, 120], None, 5), None);
    }
}
