//! Dotazy do jízdního řádu: zastávky v okolí, odjezdy, zastávky po trase.

use std::cmp::Ordering;

use chrono::{DateTime, Duration, NaiveDate};
use chrono_tz::Tz;

use super::{NO_DROP_OFF, NO_PICKUP, Timetable};
use crate::geo::haversine_m;
use crate::realtime::Delays;
use crate::text::fold;
use crate::time::gtfs_instant;

pub const MIN_RADIUS_M: f64 = 100.0;
pub const MAX_RADIUS_M: f64 = 500.0;
/// Při horší přesnosti polohy (typicky pod zemí) jdou stanice metra v nabídce dopředu.
pub const METRO_FIRST_ACCURACY_M: f64 = 100.0;
const FALLBACK_COUNT: usize = 5;
const FALLBACK_RADIUS_M: f64 = 2000.0;
const EXPIRING_DAYS: i64 = 2;
/// Spoj se považuje za odjetý až tolik sekund po očekávaném odjezdu.
pub const DEPARTED_GRACE_S: i64 = 30;
/// O kolik hodin se smí nástup jízdy lišit od jízdního řádu, aby se k ní trasa našla (#26).
pub const RIDE_ROUTE_MAX_SHIFT_H: i64 = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct NearbyGroup {
    pub group: u32,
    pub name: String,
    pub distance_m: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Departure {
    /// Index do `Timetable::trips`.
    pub trip: u32,
    /// Stanoviště, ze kterého spoj odjíždí.
    pub stop: u32,
    /// GTFS stop_id stanoviště (pro párování s realtime daty).
    pub stop_gtfs_id: String,
    pub route_short_name: String,
    pub route_id: String,
    pub route_type: u16,
    pub color: u32,
    pub headsign: String,
    pub time: DateTime<Tz>,
    pub trip_gtfs_id: String,
    /// Dopravce spoje, prázdné = neznámý.
    pub operator: String,
    pub pattern: u32,
}

/// Zastávka na trase spoje z jízdního řádu.
#[derive(Clone, Debug, PartialEq)]
pub struct TripStop {
    pub stop: u32,
    pub gtfs_id: String,
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub time: DateTime<Tz>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TripRoute {
    pub stops: Vec<TripStop>,
    /// Index zastávky nástupu.
    pub board: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StopRef {
    pub stop: u32,
    pub gtfs_id: String,
    pub name: String,
    pub distance_m: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataStatus {
    Valid,
    ExpiringSoon { days_left: i64 },
    Expired,
}

/// Zdroj odjezdů. Dnes statický GTFS, později třeba Golemio API.
pub trait DepartureSource {
    fn nearby_groups(&self, lat: f64, lon: f64, accuracy_m: f64) -> Vec<NearbyGroup>;
    fn search_groups(&self, query: &str, limit: usize) -> Vec<NearbyGroup> {
        self.search_groups_near(query, limit, None)
    }
    /// Hledání bez diakritiky; při stejné kvalitě shody blíž k `near` (lat, lon) dřív.
    /// Prázdný dotaz s polohou vrátí nejbližší zastávky.
    fn search_groups_near(&self, query: &str, limit: usize, near: Option<(f64, f64)>) -> Vec<NearbyGroup>;
    fn departures(&self, group: u32, at: DateTime<Tz>, before_min: i64, after_min: i64) -> Vec<Departure>;
    fn downstream_stops(&self, trip: u32, board_stop: u32, lat: Option<f64>, lon: Option<f64>) -> Vec<StopRef>;
    /// (route_id, short_name, route_type)
    fn search_routes(&self, query: &str, limit: usize) -> Vec<(String, String, u16)>;
    fn status(&self, today: NaiveDate) -> DataStatus;
    fn version(&self) -> &str;
}

pub struct TimetableIndex {
    pub tt: Timetable,
    /// stop → [(pattern, pozice v patternu)]
    pub(crate) stop_patterns: Vec<Vec<(u32, u32)>>,
    /// pattern → [profile]
    pub(crate) pattern_profiles: Vec<Vec<u32>>,
    /// profile → rozsah v `tt.trips` (trips jsou seřazené podle (profile, start))
    pub(crate) profile_trips: Vec<(usize, usize)>,
    group_names_folded: Vec<String>,
    group_has_metro: Vec<bool>,
    /// Staví na stanovišti některý pattern metra?
    metro_stop: Vec<bool>,
}

impl TimetableIndex {
    pub fn new(mut tt: Timetable) -> Self {
        tt.trips.sort_by_key(|t| (t.profile, t.start));
        let mut stop_patterns = vec![Vec::new(); tt.stops.len()];
        for (p, pattern) in tt.patterns.iter().enumerate() {
            for (pos, &stop) in pattern.stops.iter().enumerate() {
                stop_patterns[stop as usize].push((p as u32, pos as u32));
            }
        }
        let mut pattern_profiles = vec![Vec::new(); tt.patterns.len()];
        for (i, profile) in tt.profiles.iter().enumerate() {
            pattern_profiles[profile.pattern as usize].push(i as u32);
        }
        let mut profile_trips = vec![(0, 0); tt.profiles.len()];
        let mut i = 0;
        while i < tt.trips.len() {
            let profile = tt.trips[i].profile;
            let start = i;
            while i < tt.trips.len() && tt.trips[i].profile == profile {
                i += 1;
            }
            profile_trips[profile as usize] = (start, i);
        }
        let group_names_folded = tt.groups.iter().map(|g| fold(tt.string(g.name))).collect();
        let mut group_has_metro = vec![false; tt.groups.len()];
        let mut metro_stop = vec![false; tt.stops.len()];
        for pattern in tt.patterns.iter().filter(|p| tt.routes[p.route as usize].route_type == 1) {
            for &stop in &pattern.stops {
                group_has_metro[tt.stops[stop as usize].group as usize] = true;
                metro_stop[stop as usize] = true;
            }
        }
        TimetableIndex {
            tt,
            stop_patterns,
            pattern_profiles,
            profile_trips,
            group_names_folded,
            group_has_metro,
            metro_stop,
        }
    }

    /// Je stanoviště nástupištěm metra (staví na něm některý pattern metra)?
    pub fn is_metro_stop(&self, stop: u32) -> bool {
        self.metro_stop[stop as usize]
    }

    fn stop_coords(&self, stop: u32) -> (f64, f64) {
        let s = &self.tt.stops[stop as usize];
        (s.lat_e6 as f64 / 1e6, s.lon_e6 as f64 / 1e6)
    }

    pub(crate) fn stop_distance(&self, stop: u32, lat: f64, lon: f64) -> f64 {
        let (slat, slon) = self.stop_coords(stop);
        haversine_m(lat, lon, slat, slon)
    }

    /// Ujetá vzdálenost jízdy v metrech (#20): po trase linky `route_gtfs_id`, která vede
    /// přes obě stanoviště v tomto pořadí, jako součet úseků mezi sousedními zastávkami
    /// (u víc tras ta nejkratší). Když taková trasa v jízdním řádu není, vzdušná vzdálenost
    /// obou stanovišť. `None`, když některé stanoviště v jízdním řádu chybí.
    pub fn ride_distance_m(&self, route_gtfs_id: &str, board_stop_gtfs: &str, alight_stop_gtfs: &str) -> Option<f64> {
        let board = self.stop_by_gtfs_id(board_stop_gtfs)?;
        let alight = self.stop_by_gtfs_id(alight_stop_gtfs)?;
        let along = self.stop_patterns[board as usize]
            .iter()
            .filter(|&&(p, _)| self.tt.routes[self.tt.patterns[p as usize].route as usize].gtfs_id == route_gtfs_id)
            .filter_map(|&(p, from)| {
                let stops = &self.tt.patterns[p as usize].stops;
                let to = (from as usize + 1..stops.len()).find(|&i| stops[i] == alight)?;
                Some(stops[from as usize..=to].windows(2).map(|w| self.stop_distance_m(w[0], w[1])).sum::<f64>())
            })
            .min_by(f64::total_cmp);
        Some(along.unwrap_or_else(|| self.stop_distance_m(board, alight)))
    }

    /// Vzdušná vzdálenost dvou stanovišť v metrech.
    pub(crate) fn stop_distance_m(&self, a: u32, b: u32) -> f64 {
        let (lat, lon) = self.stop_coords(b);
        self.stop_distance(a, lat, lon)
    }

    fn group_ref(&self, group: u32, distance_m: f64) -> NearbyGroup {
        NearbyGroup { group, name: self.tt.group_name(group).to_string(), distance_m }
    }

    /// Souřadnice prvního stanoviště skupiny (lat, lon).
    pub fn group_coords(&self, group: u32) -> (f64, f64) {
        self.stop_coords(self.group_first_stop(group))
    }

    /// Staví ve skupině metro?
    pub fn group_has_metro(&self, group: u32) -> bool {
        self.group_has_metro[group as usize]
    }

    /// Vzdálenost každé skupiny (nejbližší stanoviště) od bodu.
    fn group_distances(&self, lat: f64, lon: f64) -> Vec<f64> {
        let mut best = vec![f64::INFINITY; self.tt.groups.len()];
        for (i, stop) in self.tt.stops.iter().enumerate() {
            let d = self.stop_distance(i as u32, lat, lon);
            let slot = &mut best[stop.group as usize];
            if d < *slot {
                *slot = d;
            }
        }
        best
    }

    /// Skupina, do které patří stanoviště.
    pub fn group_of_stop(&self, stop: u32) -> u32 {
        self.tt.stops[stop as usize].group
    }

    /// První stanoviště skupiny (pro ručně zadanou linku bez konkrétního spoje).
    pub fn group_first_stop(&self, group: u32) -> u32 {
        self.tt.groups[group as usize].stops[0]
    }

    pub fn trip_by_gtfs_id(&self, id: &str) -> Option<u32> {
        self.tt.trips.iter().position(|t| t.gtfs_id == id).map(|i| i as u32)
    }

    pub fn stop_by_gtfs_id(&self, id: &str) -> Option<u32> {
        self.tt.stops.iter().position(|s| s.gtfs_id == id).map(|i| i as u32)
    }

    /// Označení stanoviště (např. „A“, „1“), pokud existuje.
    pub fn platform(&self, stop: u32) -> Option<&str> {
        self.tt.stops[stop as usize].platform.map(|p| self.tt.string(p))
    }

    /// Celá trasa spoje z jízdního řádu (všechny zastávky patternu v pořadí) s časy.
    /// Den služby a pozice nástupu se hledají přes `dep.time`, takže to funguje i pro
    /// linky projíždějící stejnou zastávku dvakrát a pro noční spoje (časy ≥ 24 h).
    pub fn trip_route(&self, dep: &Departure) -> TripRoute {
        let trip = &self.tt.trips[dep.trip as usize];
        let profile = &self.tt.profiles[trip.profile as usize];
        let pattern = &self.tt.patterns[profile.pattern as usize];
        let day = dep.time.date_naive();
        let found = [day - Duration::days(1), day, day + Duration::days(1)].into_iter().find_map(|d| {
            (0..pattern.stops.len())
                .find(|&pos| pattern.stops[pos] == dep.stop && gtfs_instant(d, trip.start + profile.offsets[pos]) == dep.time)
                .map(|pos| (d, pos))
        });
        let (service_date, board) = match found {
            Some((d, pos)) => (d, Some(pos)),
            None => (day, None),
        };
        TripRoute { stops: self.route_stops(dep.trip, service_date), board }
    }

    /// Trasa spoje probíhající jízdy (#26): spoj a stanoviště podle GTFS id, nástup podle
    /// `board_time`. To je očekávaný čas nástupu (jízdní řád + zpoždění, nebo okamžik startu
    /// jízdy), proto se den služby a pozice nástupu hledají jako nejbližší čas, ne přesná shoda.
    /// Neznámý spoj nebo stanoviště, nebo nástup víc než [`RIDE_ROUTE_MAX_SHIFT_H`] od jízdního
    /// řádu → `None`.
    pub fn ride_route(&self, trip_gtfs_id: &str, board_stop_gtfs_id: &str, board_time: DateTime<Tz>) -> Option<TripRoute> {
        let trip_ix = self.trip_by_gtfs_id(trip_gtfs_id)?;
        let stop = self.stop_by_gtfs_id(board_stop_gtfs_id)?;
        let trip = &self.tt.trips[trip_ix as usize];
        let profile = &self.tt.profiles[trip.profile as usize];
        let pattern = &self.tt.patterns[profile.pattern as usize];
        let day = board_time.date_naive();
        let (shift, service_date, pos) = [day - Duration::days(1), day, day + Duration::days(1)]
            .into_iter()
            .flat_map(|d| {
                (0..pattern.stops.len()).filter(|&pos| pattern.stops[pos] == stop).map(move |pos| {
                    let t = gtfs_instant(d, trip.start + profile.offsets[pos]);
                    ((t - board_time).num_seconds().abs(), d, pos)
                })
            })
            .min_by_key(|&(shift, _, _)| shift)?;
        if shift > RIDE_ROUTE_MAX_SHIFT_H * 3600 {
            return None;
        }
        Some(TripRoute { stops: self.route_stops(trip_ix, service_date), board: Some(pos) })
    }

    /// Zastávky spoje `trip` v den služby `service_date` s časy z jízdního řádu.
    fn route_stops(&self, trip: u32, service_date: NaiveDate) -> Vec<TripStop> {
        let trip = &self.tt.trips[trip as usize];
        let profile = &self.tt.profiles[trip.profile as usize];
        let pattern = &self.tt.patterns[profile.pattern as usize];
        pattern
            .stops
            .iter()
            .zip(&profile.offsets)
            .map(|(&stop, &offset)| {
                let s = &self.tt.stops[stop as usize];
                TripStop {
                    stop,
                    gtfs_id: s.gtfs_id.clone(),
                    name: self.tt.stop_name(stop).to_string(),
                    lat: s.lat_e6 as f64 / 1e6,
                    lon: s.lon_e6 as f64 / 1e6,
                    time: gtfs_instant(service_date, trip.start + offset),
                }
            })
            .collect()
    }
}

/// Z odjezdů seřazených podle času ponechá jen nejbližší pro každou dvojici linka + směr.
pub fn next_per_direction(departures: Vec<Departure>) -> Vec<Departure> {
    let mut seen = std::collections::HashSet::new();
    departures
        .into_iter()
        .filter(|d| seen.insert((d.route_id.clone(), d.headsign.clone())))
        .collect()
}

/// Odjezd na tabuli Nástupu: jízdní řád + zpoždění z realtime dat.
#[derive(Clone, Debug, PartialEq)]
pub struct BoardRow {
    pub dep: Departure,
    /// Zpoždění v sekundách (záporné = náskok), `None` = neznámé.
    pub delay_s: Option<i32>,
    /// Očekávaný odjezd (jízdní řád + zpoždění).
    pub expected: DateTime<Tz>,
}

/// Rozdělí odjezdy na nadcházející (nejbližší neodjetý spoj pro každou linku a směr,
/// podle očekávaného času) a právě odjeté (posledních `recent_min` minut, nejnovější první).
pub fn board_rows(deps: Vec<Departure>, delays: &Delays, now: DateTime<Tz>, recent_min: i64) -> (Vec<BoardRow>, Vec<BoardRow>) {
    let mut rows: Vec<BoardRow> = deps
        .into_iter()
        .map(|dep| {
            let delay_s = delays.at(&dep.trip_gtfs_id, &dep.stop_gtfs_id);
            let expected = dep.time + Duration::seconds(delay_s.unwrap_or(0) as i64);
            BoardRow { dep, delay_s, expected }
        })
        .collect();
    rows.sort_by(|a, b| a.expected.cmp(&b.expected).then_with(|| a.dep.route_short_name.cmp(&b.dep.route_short_name)));
    let departed = |r: &BoardRow| r.expected + Duration::seconds(DEPARTED_GRACE_S) < now;
    let (gone, coming): (Vec<_>, Vec<_>) = rows.into_iter().partition(departed);
    let upcoming = next_rows_per_direction(coming);
    let since = now - Duration::minutes(recent_min);
    let recent = next_rows_per_direction(gone.into_iter().rev().filter(|r| r.expected >= since).collect());
    (upcoming, recent)
}

/// Vybraný řádek tabule: zvolený spoj (aktuální verze z tabule, jinak jeho uložená podoba,
/// i když už ze seznamu zmizel), bez volby nejbližší nadcházející.
pub fn pick_row(up: &[BoardRow], recent: &[BoardRow], chosen: Option<&BoardRow>) -> Option<BoardRow> {
    match chosen {
        Some(c) => Some(
            up.iter()
                .chain(recent)
                .find(|r| (r.dep.trip, r.dep.stop) == (c.dep.trip, c.dep.stop))
                .unwrap_or(c)
                .clone(),
        ),
        None => up.first().cloned(),
    }
}

/// Jak daleko do minulosti smí jít čas nástupu převzatý z odjezdu spoje (#22); stejné okno
/// jako „Právě odjelo“ na tabuli.
pub const RIDE_START_MAX_PAST_MIN: i64 = 5;

/// Čas nástupu nové jízdy (#22): když zvolený spoj už odjel (`expected` = jízdní řád +
/// zpoždění) a nejvýš před [`RIDE_START_MAX_PAST_MIN`] minutami, jízda začíná jeho odjezdem;
/// jinak časem klepnutí na Start (`now`).
pub fn ride_start(expected: Option<DateTime<Tz>>, now: DateTime<Tz>) -> DateTime<Tz> {
    match expected {
        Some(e) if e < now && now - e <= Duration::minutes(RIDE_START_MAX_PAST_MIN) => e,
        _ => now,
    }
}

/// „za 3 min“, „teď“, „před 3 min“ (celé minuty, okolí ±1 min je „teď“).
pub fn when_label(expected: DateTime<Tz>, now: DateTime<Tz>) -> String {
    let m = (expected - now).num_minutes();
    match m {
        1.. => format!("za {m} min"),
        0 => "teď".to_string(),
        _ => format!("před {} min", -m),
    }
}

/// Druh zpoždění pro zobrazení času.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DelayKind {
    Unknown,
    OnTime,
    Late,
    Early,
}

/// Čas odjezdu pro UI: jízdní řád, skutečný čas (jen při zpoždění/předčasu) a popisek.
#[derive(Clone, Debug, PartialEq)]
pub struct TimeDisplay {
    pub scheduled: String,
    pub actual: Option<String>,
    pub kind: DelayKind,
    pub detail: String,
}

/// Sestaví zobrazení času: „14:20“, případně „14:22“ a „+2 min · za 5 min“.
pub fn time_display(scheduled: DateTime<Tz>, delay_s: Option<i32>, now: DateTime<Tz>) -> TimeDisplay {
    let hm = |d: DateTime<Tz>| d.format("%H:%M").to_string();
    let Some(delay) = delay_s else {
        return TimeDisplay {
            scheduled: hm(scheduled),
            actual: None,
            kind: DelayKind::Unknown,
            detail: when_label(scheduled, now),
        };
    };
    let countdown = when_label(scheduled + Duration::seconds(delay as i64), now);
    if delay.abs() < 60 {
        return TimeDisplay {
            scheduled: hm(scheduled),
            actual: None,
            kind: DelayKind::OnTime,
            detail: format!("včas · {countdown}"),
        };
    }
    // Minuty zpoždění zaokrouhlené; skutečný čas z nich, aby „14:20 +2 → 14:22“ vždy sedělo.
    let mins = (delay as f64 / 60.0).round() as i64;
    let (kind, sign) = if mins >= 0 { (DelayKind::Late, '+') } else { (DelayKind::Early, '−') };
    TimeDisplay {
        scheduled: hm(scheduled),
        actual: Some(hm(scheduled + Duration::minutes(mins))),
        kind,
        detail: format!("{sign}{} min · {countdown}", mins.abs()),
    }
}

/// Stav „vyrazte“ v detailu spojení.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoStatus {
    /// První spoj už odjel (podle zpoždění).
    Gone,
    /// Odchod teď (nebo už měl být).
    Now,
    /// Odchod za N minut (zaokrouhleno nahoru), nejvýš `GO_COUNTDOWN_MAX_MIN`.
    InMin(i64),
    /// Odchod později než za `GO_COUNTDOWN_MAX_MIN`: ukáže se čas odchodu.
    At(DateTime<Tz>),
}

/// Nad tolik minut se místo odpočtu ukáže čas odchodu.
pub const GO_COUNTDOWN_MAX_MIN: i64 = 90;

impl GoStatus {
    pub fn text(self) -> String {
        match self {
            GoStatus::Gone => "Ujelo".into(),
            GoStatus::Now => "Vyrazte hned".into(),
            GoStatus::InMin(n) => format!("Vyrazte do {n} min"),
            GoStatus::At(t) => format!("Odchod v {}", t.format("%H:%M")),
        }
    }
}

/// „Ujelo“, když první jízda (`first_dep` + zpoždění zaokrouhlené na minuty jako v
/// `time_display`, s tolerancí `DEPARTED_GRACE_S`) už odjela; jinak minuty do `leave`
/// (nad `GO_COUNTDOWN_MAX_MIN` čas odchodu).
pub fn go_status(leave: DateTime<Tz>, first_dep: Option<DateTime<Tz>>, delay_s: Option<i32>, now: DateTime<Tz>) -> GoStatus {
    if let Some(dep) = first_dep {
        let mins = (delay_s.unwrap_or(0) as f64 / 60.0).round() as i64;
        if dep + Duration::minutes(mins) + Duration::seconds(DEPARTED_GRACE_S) < now {
            return GoStatus::Gone;
        }
    }
    let secs = (leave - now).num_seconds();
    match (secs + 59) / 60 {
        _ if secs <= 0 => GoStatus::Now,
        n if n <= GO_COUNTDOWN_MAX_MIN => GoStatus::InMin(n),
        _ => GoStatus::At(leave),
    }
}

/// „3 zastávky“ se správným skloňováním.
pub fn stops_text(n: usize) -> String {
    match n {
        1 => "1 zastávka".into(),
        2..=4 => format!("{n} zastávky"),
        _ => format!("{n} zastávek"),
    }
}

fn next_rows_per_direction(rows: Vec<BoardRow>) -> Vec<BoardRow> {
    let mut seen = std::collections::HashSet::new();
    rows.into_iter().filter(|r| seen.insert((r.dep.route_id.clone(), r.dep.headsign.clone()))).collect()
}

fn by_distance(a: &NearbyGroup, b: &NearbyGroup) -> Ordering {
    a.distance_m.partial_cmp(&b.distance_m).unwrap_or(Ordering::Equal)
}

fn match_rank(haystack: &str, needle: &str) -> Option<u8> {
    if haystack.starts_with(needle) {
        Some(0)
    } else if haystack.split([' ', '-', ',', '/', '.']).any(|w| w.starts_with(needle)) {
        Some(1)
    } else if haystack.contains(needle) {
        Some(2)
    } else {
        None
    }
}

impl DepartureSource for TimetableIndex {
    fn nearby_groups(&self, lat: f64, lon: f64, accuracy_m: f64) -> Vec<NearbyGroup> {
        let radius = accuracy_m.clamp(MIN_RADIUS_M, MAX_RADIUS_M);
        let mut all: Vec<NearbyGroup> =
            self.group_distances(lat, lon).iter().enumerate().map(|(g, &d)| self.group_ref(g as u32, d)).collect();
        all.sort_by(by_distance);
        let within: Vec<_> = all.iter().filter(|g| g.distance_m <= radius).cloned().collect();
        let mut out = if within.is_empty() {
            all.into_iter().filter(|g| g.distance_m <= FALLBACK_RADIUS_M).take(FALLBACK_COUNT).collect()
        } else {
            within
        };
        if accuracy_m > METRO_FIRST_ACCURACY_M {
            // Stabilní řazení: metro napřed, jinak podle vzdálenosti.
            out.sort_by_key(|g| !self.group_has_metro(g.group));
        }
        out
    }

    fn search_groups_near(&self, query: &str, limit: usize, near: Option<(f64, f64)>) -> Vec<NearbyGroup> {
        let q = fold(query.trim());
        let dist = near.map(|(lat, lon)| self.group_distances(lat, lon));
        let d = |g: usize| dist.as_ref().map_or(0.0, |v| v[g]);
        if q.is_empty() {
            let Some(dist) = &dist else { return Vec::new() };
            let mut all: Vec<NearbyGroup> = dist.iter().enumerate().map(|(g, &d)| self.group_ref(g as u32, d)).collect();
            all.sort_by(by_distance);
            all.truncate(limit);
            return all;
        }
        let mut hits: Vec<(u8, f64, &str, u32)> = self
            .group_names_folded
            .iter()
            .enumerate()
            .filter_map(|(g, name)| match_rank(name, &q).map(|r| (r, d(g), name.as_str(), g as u32)))
            .collect();
        hits.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(b.2)));
        hits.into_iter().take(limit).map(|(_, dm, _, g)| self.group_ref(g, dm)).collect()
    }

    fn departures(&self, group: u32, at: DateTime<Tz>, before_min: i64, after_min: i64) -> Vec<Departure> {
        let from = at - Duration::minutes(before_min);
        let to = at + Duration::minutes(after_min);
        let today = at.date_naive();
        let mut out = Vec::new();
        for &stop in &self.tt.groups[group as usize].stops {
            for &(p, pos) in &self.stop_patterns[stop as usize] {
                let pattern = &self.tt.patterns[p as usize];
                let pos = pos as usize;
                if pattern.flags[pos] & NO_PICKUP != 0 || pos + 1 == pattern.stops.len() {
                    continue;
                }
                let route = &self.tt.routes[pattern.route as usize];
                for &profile_idx in &self.pattern_profiles[p as usize] {
                    let offset = self.tt.profiles[profile_idx as usize].offsets[pos] as i64;
                    let (lo, hi) = self.profile_trips[profile_idx as usize];
                    let trips = &self.tt.trips[lo..hi];
                    // Včerejší služba (časy ≥ 24 h), dnešní a zítřejší (okno přes půlnoc).
                    for service_date in [today - Duration::days(1), today, today + Duration::days(1)] {
                        let base = gtfs_instant(service_date, 0);
                        let start_min = (from - base).num_seconds() - offset;
                        let start_max = (to - base).num_seconds() - offset;
                        if start_max < 0 {
                            continue;
                        }
                        let first = trips.partition_point(|t| (t.start as i64) < start_min);
                        for (k, trip) in trips[first..].iter().enumerate() {
                            if trip.start as i64 > start_max {
                                break;
                            }
                            if !self.tt.service_runs(trip.service, service_date) {
                                continue;
                            }
                            out.push(Departure {
                                trip: (lo + first + k) as u32,
                                stop,
                                stop_gtfs_id: self.tt.stops[stop as usize].gtfs_id.clone(),
                                route_short_name: route.short_name.clone(),
                                route_id: route.gtfs_id.clone(),
                                route_type: route.route_type,
                                color: route.color,
                                headsign: self.tt.string(trip.headsign).to_string(),
                                time: gtfs_instant(service_date, trip.start + offset as u32),
                                trip_gtfs_id: trip.gtfs_id.clone(),
                                operator: trip.operator.map(|o| self.tt.string(o).to_string()).unwrap_or_default(),
                                pattern: p,
                            });
                        }
                    }
                }
            }
        }
        out.sort_by(|a, b| a.time.cmp(&b.time).then_with(|| a.route_short_name.cmp(&b.route_short_name)));
        out
    }

    fn downstream_stops(&self, trip: u32, board_stop: u32, lat: Option<f64>, lon: Option<f64>) -> Vec<StopRef> {
        let Some(trip) = self.tt.trips.get(trip as usize) else { return Vec::new() };
        let pattern = &self.tt.patterns[self.tt.profiles[trip.profile as usize].pattern as usize];
        let Some(pos) = pattern.stops.iter().position(|&s| s == board_stop) else { return Vec::new() };
        let mut out: Vec<StopRef> = pattern
            .stops
            .iter()
            .zip(&pattern.flags)
            .skip(pos + 1)
            .filter(|&(_, &flags)| flags & NO_DROP_OFF == 0)
            .map(|(&stop, _)| StopRef {
                stop,
                gtfs_id: self.tt.stops[stop as usize].gtfs_id.clone(),
                name: self.tt.stop_name(stop).to_string(),
                distance_m: lat.zip(lon).map(|(la, lo)| self.stop_distance(stop, la, lo)),
            })
            .collect();
        if lat.is_some() && lon.is_some() {
            out.sort_by(|a, b| a.distance_m.partial_cmp(&b.distance_m).unwrap_or(Ordering::Equal));
        }
        out
    }

    fn search_routes(&self, query: &str, limit: usize) -> Vec<(String, String, u16)> {
        let q = fold(query.trim());
        if q.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(u8, usize, &str, usize)> = self
            .tt
            .routes
            .iter()
            .enumerate()
            .filter_map(|(i, r)| {
                let name = fold(&r.short_name);
                let rank = if name == q { Some(0) } else { match_rank(&name, &q).map(|r| r + 1) };
                rank.map(|rank| (rank, r.short_name.len(), r.short_name.as_str(), i))
            })
            .collect();
        hits.sort();
        hits.into_iter()
            .take(limit)
            .map(|(_, _, _, i)| {
                let r = &self.tt.routes[i];
                (r.gtfs_id.clone(), r.short_name.clone(), r.route_type)
            })
            .collect()
    }

    fn status(&self, today: NaiveDate) -> DataStatus {
        let days_left = (self.tt.feed_end - today).num_days();
        if days_left < 0 {
            DataStatus::Expired
        } else if days_left <= EXPIRING_DAYS {
            DataStatus::ExpiringSoon { days_left }
        } else {
            DataStatus::Valid
        }
    }

    fn version(&self) -> &str {
        &self.tt.version
    }
}

#[cfg(test)]
mod when_tests {

    fn go_t(h: u32, m: u32, sec: u32) -> DateTime<Tz> {
        TZ.with_ymd_and_hms(2026, 11, 16, h, m, sec).unwrap()
    }

    #[test]
    fn ride_start_from_departed_trip() {
        let now = go_t(12, 0, 0);
        // Spoj odjel v 11:58 (jízdní řád + zpoždění) → jízda začíná v 11:58.
        assert_eq!(ride_start(Some(go_t(11, 58, 0)), now), go_t(11, 58, 0));
        // Hranice okna 5 min: 11:55 ještě ano, 11:54:59 už ne.
        assert_eq!(ride_start(Some(go_t(11, 55, 0)), now), go_t(11, 55, 0));
        assert_eq!(ride_start(Some(go_t(11, 54, 59)), now), now);
        // Spoj ještě neodjel, nebo žádný spoj → čas klepnutí.
        assert_eq!(ride_start(Some(go_t(12, 3, 0)), now), now);
        assert_eq!(ride_start(None, now), now);
    }

    #[test]
    fn go_status_countdown() {
        let leave = go_t(8, 0, 0);
        assert_eq!(go_status(leave, None, None, go_t(7, 58, 0)), GoStatus::InMin(2));
        assert_eq!(go_status(leave, None, None, go_t(7, 58, 30)), GoStatus::InMin(2));
        assert_eq!(go_status(leave, None, None, go_t(8, 0, 0)), GoStatus::Now);
        assert_eq!(go_status(leave, None, None, go_t(8, 5, 0)), GoStatus::Now);
        assert_eq!(GoStatus::InMin(2).text(), "Vyrazte do 2 min");
        assert_eq!(GoStatus::Now.text(), "Vyrazte hned");
    }

    #[test]
    fn go_status_gone_boundary() {
        let dep = go_t(8, 0, 0);
        let leave = go_t(7, 55, 0);
        assert_eq!(go_status(leave, Some(dep), None, go_t(8, 0, 30)), GoStatus::Now);
        assert_eq!(go_status(leave, Some(dep), None, go_t(8, 0, 31)), GoStatus::Gone);
        assert_eq!(GoStatus::Gone.text(), "Ujelo");
        // Zpoždění 125 s se zobrazí jako +2 min: odjezd 8:02.
        assert_eq!(go_status(leave, Some(dep), Some(125), go_t(8, 2, 30)), GoStatus::Now);
        assert_eq!(go_status(leave, Some(dep), Some(125), go_t(8, 2, 31)), GoStatus::Gone);
        // Zpoždění pod 30 s se zaokrouhlí na 0 min jako v time_display.
        assert_eq!(go_status(leave, Some(dep), Some(29), go_t(8, 0, 31)), GoStatus::Gone);
    }

    #[test]
    fn go_status_far_future_shows_clock() {
        let leave = go_t(9, 30, 0);
        // Do 90 min odpočet, dál čas odchodu.
        assert_eq!(go_status(leave, None, None, go_t(8, 0, 0)), GoStatus::InMin(90));
        assert_eq!(go_status(leave, None, None, go_t(7, 59, 59)), GoStatus::At(leave));
        assert_eq!(GoStatus::At(leave).text(), "Odchod v 09:30");
        // Zítřejší hledání: ne „Vyrazte do 1250 min“.
        let tomorrow = TZ.with_ymd_and_hms(2026, 11, 17, 7, 5, 0).unwrap();
        assert_eq!(go_status(tomorrow, None, None, go_t(10, 15, 0)).text(), "Odchod v 07:05");
    }

    #[test]
    fn stops_plural() {
        assert_eq!(stops_text(1), "1 zastávka");
        assert_eq!(stops_text(3), "3 zastávky");
        assert_eq!(stops_text(6), "6 zastávek");
    }
    use super::*;
    use crate::time::TZ;
    use chrono::TimeZone;

    #[test]
    fn when_label_future_now_past() {
        let t = |h, m, s| TZ.with_ymd_and_hms(2026, 10, 31, h, m, s).unwrap();
        let now = t(21, 0, 0);
        assert_eq!(when_label(t(21, 3, 0), now), "za 3 min");
        assert_eq!(when_label(t(21, 0, 40), now), "teď");
        assert_eq!(when_label(t(20, 59, 30), now), "teď");
        assert_eq!(when_label(t(20, 57, 0), now), "před 3 min");
    }

    fn t16(h: u32, m: u32) -> DateTime<Tz> {
        TZ.with_ymd_and_hms(2026, 11, 16, h, m, 0).unwrap()
    }

    #[test]
    fn time_display_late_ontime_unknown_early() {
        let now = t16(14, 17);
        assert_eq!(
            time_display(t16(14, 20), Some(120), now),
            TimeDisplay {
                scheduled: "14:20".into(),
                actual: Some("14:22".into()),
                kind: DelayKind::Late,
                detail: "+2 min · za 5 min".into()
            }
        );
        assert_eq!(time_display(t16(14, 24), Some(20), now).detail, "včas · za 7 min");
        assert_eq!(time_display(t16(14, 24), Some(20), now).actual, None);
        let u = time_display(t16(14, 24), None, now);
        assert_eq!((u.kind, u.detail.as_str(), u.actual), (DelayKind::Unknown, "za 7 min", None));
        let e = time_display(t16(14, 20), Some(-70), now);
        assert_eq!(
            (e.kind, e.actual.as_deref(), e.detail.as_str()),
            (DelayKind::Early, Some("14:19"), "−1 min · za 1 min")
        );
    }

    #[test]
    fn delay_across_midnight() {
        let d = time_display(t16(23, 58), Some(300), t16(23, 55));
        assert_eq!(d.actual.as_deref(), Some("00:03"));
        assert_eq!(d.detail, "+5 min · za 8 min");
    }
}
