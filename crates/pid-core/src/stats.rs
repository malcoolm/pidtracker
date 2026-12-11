//! Statistiky jízd po osobách a obdobích.

use std::collections::{BTreeMap, HashMap};

use chrono::{Datelike, Duration, NaiveDate, Weekday};

use crate::ride::{Ride, RideStatus, RouteKind};
use crate::time::TZ;

/// Do celkového času se nepočítají jízdy delší než 6 h (zapomenutý Výstup).
pub const MAX_COUNTED_MINUTES: i64 = 360;
const TOP_ROUTES: usize = 5;
pub const TOP_VEHICLES: usize = 10;
const MONTHS_CS: [&str; 12] = [
    "leden", "únor", "březen", "duben", "květen", "červen", "červenec", "srpen", "září", "říjen", "listopad",
    "prosinec",
];
const WEEKDAYS_CS: [&str; 7] = ["Po", "Út", "St", "Čt", "Pá", "So", "Ne"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeriodKind {
    Week,
    Month,
    Year,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Period {
    Week { iso_year: i32, week: u32 },
    Month { year: i32, month: u32 },
    Year(i32),
    All,
}

fn week_start(iso_year: i32, week: u32) -> NaiveDate {
    NaiveDate::from_isoywd_opt(iso_year, week, Weekday::Mon).expect("platný ISO týden")
}

fn week_of(d: NaiveDate) -> Period {
    let w = d.iso_week();
    Period::Week { iso_year: w.year(), week: w.week() }
}

impl Period {
    pub fn containing(kind: PeriodKind, d: NaiveDate) -> Self {
        match kind {
            PeriodKind::Week => week_of(d),
            PeriodKind::Month => Period::Month { year: d.year(), month: d.month() },
            PeriodKind::Year => Period::Year(d.year()),
            PeriodKind::All => Period::All,
        }
    }

    pub fn kind(&self) -> PeriodKind {
        match self {
            Period::Week { .. } => PeriodKind::Week,
            Period::Month { .. } => PeriodKind::Month,
            Period::Year(_) => PeriodKind::Year,
            Period::All => PeriodKind::All,
        }
    }

    fn shift(&self, delta: i32) -> Self {
        match *self {
            Period::Week { iso_year, week } => week_of(week_start(iso_year, week) + Duration::weeks(delta as i64)),
            Period::Month { year, month } => {
                let idx = year * 12 + month as i32 - 1 + delta;
                Period::Month { year: idx.div_euclid(12), month: idx.rem_euclid(12) as u32 + 1 }
            }
            Period::Year(y) => Period::Year(y + delta),
            Period::All => Period::All,
        }
    }

    pub fn prev(&self) -> Self {
        self.shift(-1)
    }

    pub fn next(&self) -> Self {
        self.shift(1)
    }

    pub fn contains(&self, d: NaiveDate) -> bool {
        match *self {
            Period::All => true,
            p => Period::containing(p.kind(), d) == p,
        }
    }

    pub fn label_cs(&self) -> String {
        match *self {
            Period::Week { iso_year, week } => {
                let from = week_start(iso_year, week);
                let to = from + Duration::days(6);
                format!(
                    "týden {week}/{iso_year} ({}. {}. – {}. {}.)",
                    from.day(),
                    from.month(),
                    to.day(),
                    to.month()
                )
            }
            Period::Month { year, month } => format!("{} {year}", MONTHS_CS[month as usize - 1]),
            Period::Year(y) => y.to_string(),
            Period::All => "Celkem".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StatsQuery {
    pub period: Period,
    /// Prázdné = všichni, kdo v období jeli.
    pub persons: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PersonStats {
    pub person: String,
    pub rides: u32,
    pub minutes: i64,
    /// Ujetá vzdálenost v metrech (jen jízdy se známou výstupní zastávkou a vzdáleností).
    pub distance_m: f64,
    /// Sestupně podle počtu.
    pub by_kind: Vec<(RouteKind, u32)>,
    /// Max. 5, sestupně podle počtu, při shodě abecedně.
    pub top_routes: Vec<(String, u32)>,
    /// Počty jízd podle dopravce, sestupně (bez neznámého dopravce).
    pub by_operator: Vec<(String, u32)>,
    /// Nejčastější vozy (max. 10), sestupně (bez neznámého vozu).
    pub by_vehicle: Vec<VehicleCount>,
    /// Počty jízd podle typu vozu (#18), sestupně (bez neznámého typu).
    pub by_vehicle_type: Vec<(String, u32)>,
    /// Týden → dny Po..Ne, měsíc → dny 1..N, rok → měsíce 1..12, celkem → roky.
    pub series: Vec<(String, u32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VehicleCount {
    /// Dopravce: stejné číslo u jiného dopravce je jiný vůz (#40).
    pub operator: String,
    pub vehicle: String,
    pub rides: u32,
    /// Nejnovější známá SPZ vozu v období.
    pub plate: Option<String>,
    /// Nejnovější známý typ vozu (#18).
    pub vehicle_type: Option<String>,
}

fn local_date(r: &Ride) -> NaiveDate {
    r.board_time.with_timezone(&TZ).date_naive()
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let next = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    (NaiveDate::from_ymd_opt(next.0, next.1, 1).expect("1. den měsíce existuje vždy") - Duration::days(1)).day()
}

fn series(period: Period, dates: &[NaiveDate]) -> Vec<(String, u32)> {
    let count = |f: &dyn Fn(&NaiveDate) -> bool| dates.iter().filter(|d| f(d)).count() as u32;
    match period {
        Period::Week { .. } => WEEKDAYS_CS
            .iter()
            .enumerate()
            .map(|(i, name)| (name.to_string(), count(&|d| d.weekday().num_days_from_monday() as usize == i)))
            .collect(),
        Period::Month { year, month } => (1..=days_in_month(year, month))
            .map(|day| (day.to_string(), count(&|d| d.day() == day)))
            .collect(),
        Period::Year(_) => (1..=12).map(|m| (m.to_string(), count(&|d| d.month() == m))).collect(),
        Period::All => {
            let (Some(min), Some(max)) = (dates.iter().map(|d| d.year()).min(), dates.iter().map(|d| d.year()).max())
            else {
                return Vec::new();
            };
            (min..=max).map(|y| (y.to_string(), count(&|d| d.year() == y))).collect()
        }
    }
}

fn sorted_counts<K: Ord + Clone>(map: HashMap<K, u32>) -> Vec<(K, u32)> {
    let mut v: Vec<_> = map.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v
}

/// Vyfiltruje dokončené, nesmazané jízdy v období, seskupené podle osoby (malá písmena).
fn filtered_by_person<'a>(rides: &'a [Ride], q: &StatsQuery) -> BTreeMap<String, Vec<&'a Ride>> {
    let wanted: Vec<String> = q.persons.iter().map(|p| p.to_lowercase()).collect();
    let mut per_person: BTreeMap<String, Vec<&Ride>> = wanted.iter().map(|p| (p.clone(), Vec::new())).collect();
    for r in rides {
        if r.deleted || r.status != RideStatus::Done || !q.period.contains(local_date(r)) {
            continue;
        }
        let person = r.person.to_lowercase();
        if wanted.is_empty() || wanted.contains(&person) {
            per_person.entry(person).or_default().push(r);
        }
    }
    per_person
}

/// Statistiky z již vyfiltrovaných jízd; `all` slouží k dohledání SPZ vozu.
/// Vzdálenost jízdy v metrech, pokud ji jde určit (počítá se z jízdního řádu mimo `pid-core::stats`).
pub type DistanceFn<'a> = &'a dyn Fn(&Ride) -> Option<f64>;

/// Slovo k počtu jízd: „1 jízda“, „3 jízdy“, „5 jízd“ (jako `stops_text`).
pub fn rides_word(n: u32) -> &'static str {
    match n {
        1 => "jízda",
        2..=4 => "jízdy",
        _ => "jízd",
    }
}

/// „0 km“, „3,4 km“, „84 km“, „1 235 km“.
pub fn km_label(meters: f64) -> String {
    let km = meters / 1000.0;
    if km > 0.0 && km < 9.95 {
        return format!("{km:.1} km").replace('.', ",");
    }
    let n = km.round() as u64;
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    format!("{out} km")
}

fn person_stats(person: String, rides: Vec<&Ride>, all: &[Ride], period: Period, distance: DistanceFn) -> PersonStats {
    let minutes = rides
        .iter()
        .filter_map(|r| r.duration_minutes())
        .filter(|&m| m > 0 && m <= MAX_COUNTED_MINUTES)
        .sum();
    let distance_m = rides.iter().filter(|r| r.alight_stop_id.is_some()).filter_map(|r| distance(r)).sum();
    let mut kinds = HashMap::new();
    let mut routes = HashMap::new();
    let mut operators = HashMap::new();
    let mut vehicles = HashMap::new();
    let mut vehicle_types = HashMap::new();
    for r in &rides {
        *kinds.entry(r.kind()).or_insert(0) += 1;
        *routes.entry(r.route_short_name.clone()).or_insert(0) += 1;
        if !r.operator.trim().is_empty() {
            *operators.entry(r.operator.trim().to_string()).or_insert(0) += 1;
        }
        if !r.vehicle.trim().is_empty() {
            *vehicles.entry((r.operator.trim().to_string(), r.vehicle.trim().to_string())).or_insert(0) += 1;
        }
        if !r.vehicle_type.trim().is_empty() {
            *vehicle_types.entry(r.vehicle_type.trim().to_string()).or_insert(0) += 1;
        }
    }
    let mut top_routes = sorted_counts(routes);
    top_routes.truncate(TOP_ROUTES);
    let mut by_vehicle = sorted_counts(vehicles);
    by_vehicle.truncate(TOP_VEHICLES);
    // SPZ ze všech jízd vozu (i jiné osoby a mimo období) – vůz má pořád stejnou.
    let by_vehicle = by_vehicle
        .into_iter()
        .map(|((operator, vehicle), n)| VehicleCount {
            plate: crate::ride::known_plate(all, &operator, &vehicle),
            vehicle_type: crate::ride::known_type(all, &operator, &vehicle),
            operator,
            vehicle,
            rides: n,
        })
        .collect();
    let dates: Vec<NaiveDate> = rides.iter().map(|r| local_date(r)).collect();
    PersonStats {
        person,
        rides: rides.len() as u32,
        minutes,
        distance_m,
        by_kind: sorted_counts(kinds),
        by_operator: sorted_counts(operators),
        by_vehicle,
        by_vehicle_type: sorted_counts(vehicle_types),
        top_routes,
        series: series(period, &dates),
    }
}

pub fn compute(rides: &[Ride], q: &StatsQuery, distance: DistanceFn) -> Vec<PersonStats> {
    filtered_by_person(rides, q)
        .into_iter()
        .map(|(person, rs)| person_stats(person, rs, rides, q.period, distance))
        .collect()
}

/// Sloučené statistiky všech osob z `q.persons` (prázdné = všichni); `person` je prázdný řetězec.
pub fn compute_combined(rides: &[Ride], q: &StatsQuery, distance: DistanceFn) -> PersonStats {
    let all: Vec<&Ride> = filtered_by_person(rides, q).into_values().flatten().collect();
    person_stats(String::new(), all, rides, q.period, distance)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ride::RideStatus;
    use crate::ride::tests::sample_ride;
    use chrono::{DateTime, Duration, NaiveDate};

    const TATA: &str = "tata@gmail.com";
    const SYN: &str = "syn@gmail.com";

    fn d(y: i32, m: u32, dd: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, dd).unwrap()
    }

    fn mk(id: &str, person: &str, start: &str, minutes: i64, route: &str, route_type: u16) -> Ride {
        let mut r = sample_ride();
        r.id = id.into();
        r.person = person.into();
        r.board_time = DateTime::parse_from_rfc3339(start).unwrap();
        r.alight_time = Some(r.board_time + Duration::minutes(minutes));
        r.route_short_name = route.into();
        r.route_type = Some(route_type);
        r
    }

    fn rides() -> Vec<Ride> {
        let mut deleted = mk("del", TATA, "2026-10-12T09:00:00+02:00", 10, "9", 0);
        deleted.deleted = true;
        let mut running = mk("run", TATA, "2026-10-13T09:00:00+02:00", 10, "9", 0);
        running.status = RideStatus::InProgress;
        running.alight_time = None;
        vec![
            mk("t1", TATA, "2026-10-05T08:00:00+02:00", 20, "22", 0),
            mk("t2", TATA, "2026-10-05T08:30:00+02:00", 10, "A", 1),
            mk("t3", TATA, "2026-10-20T07:00:00+02:00", 14 * 60, "135", 3),
            deleted,
            running,
            mk("s1", SYN, "2026-10-21T15:00:00+02:00", 15, "22", 0),
            mk("t4", TATA, "2026-11-02T08:00:00+01:00", 12, "22", 0),
        ]
    }

    fn no_km(_: &Ride) -> Option<f64> {
        None
    }

    fn month(m: u32) -> StatsQuery {
        StatsQuery { period: Period::Month { year: 2026, month: m }, persons: vec![] }
    }

    fn person<'a>(s: &'a [PersonStats], email: &str) -> &'a PersonStats {
        s.iter().find(|p| p.person == email).unwrap()
    }

    #[test]
    fn month_per_person() {
        let s = compute(&rides(), &month(10), &no_km);
        assert_eq!(s.len(), 2);
        assert_eq!(person(&s, TATA).rides, 3);
        assert_eq!(person(&s, SYN).rides, 1);
        assert_eq!(s[0].person, SYN, "řazeno podle e-mailu");
    }

    #[test]
    fn forgotten_exit_excluded_from_time() {
        assert_eq!(person(&compute(&rides(), &month(10), &no_km), TATA).minutes, 30);
    }

    #[test]
    fn person_filter() {
        let q = StatsQuery { period: Period::Month { year: 2026, month: 10 }, persons: vec![SYN.into()] };
        let s = compute(&rides(), &q, &no_km);
        assert_eq!(s.len(), 1);
        assert_eq!((s[0].rides, s[0].minutes), (1, 15));
    }

    #[test]
    fn by_kind_and_top_routes() {
        let s = compute(&rides(), &month(10), &no_km);
        let t = person(&s, TATA);
        let mut kinds = t.by_kind.clone();
        kinds.sort();
        assert_eq!(kinds, vec![(RouteKind::Tram, 1), (RouteKind::Metro, 1), (RouteKind::Bus, 1)]);
        assert_eq!(t.top_routes, vec![("135".into(), 1), ("22".into(), 1), ("A".into(), 1)]);
    }

    #[test]
    fn all_period_counts_everything() {
        let s = compute(&rides(), &StatsQuery { period: Period::All, persons: vec![] }, &no_km);
        assert_eq!(person(&s, TATA).rides, 4);
        assert_eq!(person(&s, TATA).series, vec![("2026".into(), 4)]);
    }

    #[test]
    fn series_month_has_all_days() {
        let s = compute(&rides(), &month(10), &no_km);
        let t = person(&s, TATA);
        assert_eq!(t.series.len(), 31);
        assert_eq!(t.series.iter().map(|x| x.1).sum::<u32>(), 3);
        assert_eq!(t.series[4], ("5".into(), 2));
    }

    #[test]
    fn series_week_and_year() {
        let w = compute(&rides(), &StatsQuery { period: Period::Week { iso_year: 2026, week: 41 }, persons: vec![] }, &no_km);
        assert_eq!(person(&w, TATA).series.len(), 7);
        assert_eq!(person(&w, TATA).series[0], ("Po".into(), 2));
        let y = compute(&rides(), &StatsQuery { period: Period::Year(2026), persons: vec![] }, &no_km);
        assert_eq!(person(&y, TATA).series.len(), 12);
        assert_eq!(person(&y, TATA).series[10], ("11".into(), 1));
    }

    #[test]
    fn combined_sums_both_persons() {
        let q = StatsQuery { period: Period::All, persons: vec![] };
        let per = compute(&rides(), &q, &no_km);
        let c = compute_combined(&rides(), &q, &no_km);
        assert_eq!(c.person, "");
        assert_eq!(c.rides, per.iter().map(|p| p.rides).sum::<u32>());
        assert_eq!(c.minutes, per.iter().map(|p| p.minutes).sum::<i64>());
        assert_eq!(c.series.len(), person(&per, TATA).series.len());
        assert_eq!(c.series.iter().map(|x| x.1).sum::<u32>(), c.rides);
        // V říjnu jela linku 22 jednou táta a jednou syn.
        let m = compute_combined(&rides(), &month(10), &no_km);
        assert_eq!(m.rides, 4);
        assert_eq!(m.top_routes.iter().find(|r| r.0 == "22").map(|r| r.1), Some(2));
        assert_eq!(m.series.len(), 31);
        assert_eq!(m.series.iter().map(|x| x.1).sum::<u32>(), 4);
    }

    #[test]
    fn period_navigation() {
        assert_eq!(Period::Month { year: 2026, month: 1 }.prev(), Period::Month { year: 2025, month: 12 });
        assert_eq!(Period::Month { year: 2026, month: 12 }.next(), Period::Month { year: 2027, month: 1 });
        assert_eq!(Period::containing(PeriodKind::Week, d(2026, 10, 25)), Period::Week { iso_year: 2026, week: 43 });
        assert_eq!(Period::Week { iso_year: 2026, week: 1 }.prev(), Period::Week { iso_year: 2025, week: 52 });
        assert_eq!(Period::Year(2026).next(), Period::Year(2027));
    }

    #[test]
    fn period_labels() {
        assert_eq!(Period::Month { year: 2026, month: 10 }.label_cs(), "říjen 2026");
        assert_eq!(Period::Week { iso_year: 2026, week: 43 }.label_cs(), "týden 43/2026 (19. 10. – 25. 10.)");
        assert_eq!(Period::Year(2026).label_cs(), "2026");
        assert_eq!(Period::All.label_cs(), "Celkem");
    }

    #[test]
    fn distance_sums_per_person_and_period() {
        let mut no_alight = mk("t5", TATA, "2026-10-06T08:00:00+02:00", 10, "22", 0);
        no_alight.alight_stop_id = None;
        let mut all = rides();
        all.push(no_alight);
        // Každá jízda 2,5 km; bez výstupní zastávky se vzdálenost nepočítá.
        let km = |r: &Ride| {
            assert!(r.alight_stop_id.is_some(), "jízda bez výstupu se nemá počítat");
            Some(2_500.0)
        };
        let oct = compute(&all, &month(10), &km);
        assert_eq!(person(&oct, TATA).distance_m, 7_500.0);
        assert_eq!(person(&oct, SYN).distance_m, 2_500.0);
        assert_eq!(compute_combined(&all, &month(10), &km).distance_m, 10_000.0);
        let total = compute(&all, &StatsQuery { period: Period::All, persons: vec![] }, &km);
        assert_eq!(person(&total, TATA).distance_m, 10_000.0);
        // Neznámá vzdálenost jízdy součet nekazí.
        let some = |r: &Ride| (r.id != "t1").then_some(1_000.0);
        assert_eq!(person(&compute(&all, &month(10), &some), TATA).distance_m, 2_000.0);
    }

    #[test]
    fn rides_word_plural() {
        assert_eq!(rides_word(0), "jízd");
        assert_eq!(rides_word(1), "jízda");
        assert_eq!(rides_word(2), "jízdy");
        assert_eq!(rides_word(4), "jízdy");
        assert_eq!(rides_word(5), "jízd");
        assert_eq!(rides_word(21), "jízd");
        assert_eq!(rides_word(124), "jízd");
    }

    #[test]
    fn km_label_rounding() {
        assert_eq!(km_label(0.0), "0 km");
        assert_eq!(km_label(3_449.0), "3,4 km");
        assert_eq!(km_label(9_960.0), "10 km");
        assert_eq!(km_label(84_400.0), "84 km");
        assert_eq!(km_label(1_234_567.0), "1 235 km");
    }
}

#[cfg(test)]
mod operator_vehicle_tests {
    use super::*;
    use crate::ride::tests::sample_ride;
    use chrono::{DateTime, Duration};

    fn mk(id: &str, operator: &str, vehicle: &str, start: &str) -> Ride {
        let mut r = sample_ride();
        r.id = id.into();
        r.operator = operator.into();
        r.vehicle = vehicle.into();
        r.board_time = DateTime::parse_from_rfc3339(start).unwrap();
        r.alight_time = Some(r.board_time + Duration::minutes(10));
        r
    }

    #[test]
    fn aggregates_by_operator_and_vehicle() {
        let rides = vec![
            mk("1", "DPP", "8758", "2026-10-05T08:00:00+02:00"),
            {
                let mut r = mk("2", "DPP", "8758", "2026-10-06T08:00:00+02:00");
                r.license_plate = "1AB 2345".into();
                r
            },
            mk("3", "DPP", "9355", "2026-10-07T08:00:00+02:00"),
            mk("4", "ARRIVA CITY a.s.", "", "2026-10-08T08:00:00+02:00"),
            mk("5", "", "1234", "2026-10-09T08:00:00+02:00"),
        ];
        let s = compute(&rides, &StatsQuery { period: Period::Month { year: 2026, month: 10 }, persons: vec![] }, &|_| None);
        let p = &s[0];
        assert_eq!(p.by_operator, vec![("DPP".into(), 3), ("ARRIVA CITY a.s.".into(), 1)]);
        let v = |operator: &str, vehicle: &str, rides: u32, plate: Option<&str>| VehicleCount {
            operator: operator.into(),
            vehicle: vehicle.into(),
            rides,
            plate: plate.map(Into::into),
            vehicle_type: None,
        };
        assert_eq!(p.by_vehicle, vec![v("DPP", "8758", 2, Some("1AB 2345")), v("", "1234", 1, None), v("DPP", "9355", 1, None)]);
    }

    #[test]
    fn top_vehicles_grouped_by_operator_and_number() {
        let typed = |id: &str, op: &str, t: &str| {
            let mut r = mk(id, op, "8758", "2026-10-05T08:00:00+02:00");
            r.vehicle_type = t.into();
            r
        };
        let rides = vec![typed("1", "DPP", "Tatra T3"), typed("2", "DPP", "Tatra T3"), typed("3", "ARRIVA", "SOR NB 12")];
        let s = compute(&rides, &StatsQuery { period: Period::Month { year: 2026, month: 10 }, persons: vec![] }, &|_| None);
        let got: Vec<(&str, u32, Option<&str>)> =
            s[0].by_vehicle.iter().map(|v| (v.operator.as_str(), v.rides, v.vehicle_type.as_deref())).collect();
        assert_eq!(got, vec![("DPP", 2, Some("Tatra T3")), ("ARRIVA", 1, Some("SOR NB 12"))]);
    }

    #[test]
    fn aggregates_by_vehicle_type() {
        let typed = |id: &str, vehicle: &str, t: &str| {
            let mut r = mk(id, "DPP", vehicle, "2026-10-05T08:00:00+02:00");
            r.vehicle_type = t.into();
            r
        };
        let rides = vec![
            typed("1", "9301", "Škoda 15T3"),
            typed("2", "9302", "Škoda 15T3"),
            typed("3", "8775", "SOR NB 12"),
            typed("4", "9301", ""),
        ];
        let s = compute(&rides, &StatsQuery { period: Period::All, persons: vec![] }, &|_| None);
        let p = &s[0];
        assert_eq!(p.by_vehicle_type, vec![("Škoda 15T3".into(), 2), ("SOR NB 12".into(), 1)]);
        let v9301 = p.by_vehicle.iter().find(|v| v.vehicle == "9301").unwrap();
        assert_eq!(v9301.vehicle_type.as_deref(), Some("Škoda 15T3"));
    }

    #[test]
    fn vehicle_list_is_capped() {
        let rides: Vec<Ride> = (0..15)
            .map(|i| mk(&i.to_string(), "DPP", &format!("{}", 1000 + i), "2026-10-05T08:00:00+02:00"))
            .collect();
        let s = compute(&rides, &StatsQuery { period: Period::All, persons: vec![] }, &|_| None);
        assert_eq!(s[0].by_vehicle.len(), TOP_VEHICLES);
    }
}

#[cfg(test)]
mod plate_lookup_tests {
    use super::*;
    use crate::ride::tests::sample_ride;
    use chrono::{DateTime, Duration};

    #[test]
    fn plate_comes_from_any_ride_of_vehicle() {
        let mk = |id: &str, person: &str, plate: &str, start: &str| {
            let mut r = sample_ride();
            r.id = id.into();
            r.person = person.into();
            r.vehicle = "8758".into();
            r.license_plate = plate.into();
            r.board_time = DateTime::parse_from_rfc3339(start).unwrap();
            r.alight_time = Some(r.board_time + Duration::minutes(10));
            r
        };
        let rides = vec![
            mk("1", "tata@gmail.com", "", "2026-10-05T08:00:00+02:00"),
            // Syn, jiný měsíc – SPZ se má přesto použít.
            mk("2", "syn@gmail.com", "1AB 2345", "2026-09-01T08:00:00+02:00"),
        ];
        let q = StatsQuery { period: Period::Month { year: 2026, month: 10 }, persons: vec!["tata@gmail.com".into()] };
        let s = compute(&rides, &q, &|_| None);
        assert_eq!(s[0].by_vehicle[0].plate.as_deref(), Some("1AB 2345"));
    }
}
