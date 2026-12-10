//! Měření pro #16/#23: kolik vozů je daleko od přímkové trasy mezi zastávkami a kolik se jich
//! v detailu spoje kvůli tomu nezobrazí (`place_vehicle` → `None`).
//!
//! ```text
//! curl -o vp.pb https://api.golemio.cz/v2/vehiclepositions/gtfsrt/vehicle_positions.pb
//! cargo run -p pid-core --example off_route -- dist/data/timetable-….pidt vp.pb [další.pb …]
//! ```
//!
//! Pro každý vůz s polohou, jehož spoj je v jízdním řádu, spočítá vzdálenost GPS od přímkové
//! trasy spoje (nejbližší úsečka mezi zastávkami) a rozdělí vozy podle druhu dopravy, toho,
//! jestli feed uvádí `current_stop_sequence`, a vzdálenosti. U vozů bez `seq` daleko od trasy
//! navíc ukáže, ve které fázi spoje jsou (před odjezdem z výchozí, na cestě, po příjezdu).

// Ruční měřicí nástroj, ne aplikace: pád na neočekávaných datech je v pořádku (#33).
#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, HashMap};

use chrono::{Duration, NaiveDate};
use pid_core::realtime::{VehicleFix, parse_vehicle_fixes, place_vehicle};
use pid_core::time::gtfs_instant;
use pid_core::timetable::{Timetable, codec};

const BUCKETS: [(f64, &str); 4] = [(50.0, "≤50 m"), (150.0, "50–150"), (300.0, "150–300"), (f64::INFINITY, ">300 m")];

fn kind(route_type: u16) -> &'static str {
    match route_type {
        0 => "tramvaj",
        1 => "metro",
        2 => "vlak",
        3 => "autobus",
        4 => "přívoz",
        7 => "lanovka",
        11 => "trolejbus",
        _ => "jiné",
    }
}

/// Vzdálenost bodu od úsečky a → b v metrech (ekvirektangulární projekce kolem bodu).
fn seg_dist(a: (f64, f64), b: (f64, f64), p: (f64, f64)) -> f64 {
    let k = 111_320.0;
    let cos = p.0.to_radians().cos();
    let xy = |(lat, lon): (f64, f64)| ((lon - p.1) * k * cos, (lat - p.0) * k);
    let (a, b) = (xy(a), xy(b));
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 { (-(a.0 * dx + a.1 * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    (a.0 + t * dx).hypot(a.1 + t * dy)
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Phase {
    BeforeStart,
    Running,
    AfterEnd,
    Unknown,
}

impl Phase {
    fn label(self) -> &'static str {
        match self {
            Phase::BeforeStart => "před odjezdem z výchozí",
            Phase::Running => "na cestě podle JŘ",
            Phase::AfterEnd => "po příjezdu na konečnou",
            Phase::Unknown => "neznámá (nejede dnes)",
        }
    }
}

struct TripInfo {
    route_type: u16,
    route: String,
    stops: Vec<(f64, f64)>,
    service: u32,
    start: u32,
    end: u32,
}

/// Fáze spoje v okamžiku `ts` (unix s): hledá den služby kolem `ts`, kdy spoj jede.
fn phase(tt: &Timetable, t: &TripInfo, ts: i64, today: NaiveDate) -> Phase {
    let mut best: Option<(i64, Phase)> = None;
    for d in [today - Duration::days(1), today, today + Duration::days(1)] {
        if !tt.service_runs(t.service, d) {
            continue;
        }
        let first = gtfs_instant(d, t.start).timestamp();
        let last = gtfs_instant(d, t.end).timestamp();
        let (gap, ph) = if ts < first {
            (first - ts, Phase::BeforeStart)
        } else if ts > last {
            (ts - last, Phase::AfterEnd)
        } else {
            (0, Phase::Running)
        };
        if best.is_none_or(|(g, _)| gap < g) {
            best = Some((gap, ph));
        }
    }
    best.map_or(Phase::Unknown, |(_, p)| p)
}

#[derive(Default)]
struct Counts {
    total: usize,
    by_bucket: [usize; 4],
    hidden: usize,
}

fn main() {
    let mut args = std::env::args().skip(1);
    let tt_path = args.next().expect("cesta k .pidt");
    let feeds: Vec<String> = args.collect();
    assert!(!feeds.is_empty(), "chybí aspoň jeden .pb");
    let tt = codec::decode(&std::fs::read(&tt_path).unwrap()).expect("neplatný .pidt");
    println!("jízdní řád {} ({} – {})", tt.version, tt.feed_start, tt.feed_end);

    let trips: HashMap<&str, TripInfo> = tt
        .trips
        .iter()
        .map(|trip| {
            let profile = &tt.profiles[trip.profile as usize];
            let pattern = &tt.patterns[profile.pattern as usize];
            let route = &tt.routes[pattern.route as usize];
            let stops = pattern
                .stops
                .iter()
                .map(|&s| {
                    let s = &tt.stops[s as usize];
                    (f64::from(s.lat_e6) / 1e6, f64::from(s.lon_e6) / 1e6)
                })
                .collect();
            let info = TripInfo {
                route_type: route.route_type,
                route: route.short_name.clone(),
                stops,
                service: trip.service,
                start: trip.start,
                end: trip.start + profile.offsets.last().copied().unwrap_or(0),
            };
            (trip.gtfs_id.as_str(), info)
        })
        .collect();

    for path in &feeds {
        report(&tt, &trips, path);
    }
}

fn report(tt: &Timetable, trips: &HashMap<&str, TripInfo>, path: &str) {
    let fixes = parse_vehicle_fixes(&std::fs::read(path).unwrap());
    let now = fixes.values().filter_map(|f| f.timestamp).max().unwrap_or(0);
    let now_dt = chrono::DateTime::from_timestamp(now, 0).unwrap().with_timezone(&pid_core::time::TZ);
    println!("\n==================== {path}");
    println!("vozů s polohou: {}, nejnovější poloha {}", fixes.len(), now_dt.format("%a %d. %m. %H:%M:%S"));

    let mut unknown_trip = 0;
    // (druh, má seq) → počty
    let mut counts: BTreeMap<(&str, bool), Counts> = BTreeMap::new();
    // vozy bez seq dál než 150 m: (druh, fáze, nad 300 m) → počet
    let mut far: BTreeMap<(&str, Phase, bool), usize> = BTreeMap::new();
    let mut samples: Vec<(f64, String)> = Vec::new();
    let mut ages_far: Vec<i64> = Vec::new();
    let mut ages_all_noseq: Vec<i64> = Vec::new();

    for (trip_id, fix) in &fixes {
        let Some(t) = trips.get(trip_id.as_str()) else {
            unknown_trip += 1;
            continue;
        };
        if t.stops.len() < 2 {
            continue;
        }
        let p = (fix.lat, fix.lon);
        let d = t.stops.windows(2).map(|w| seg_dist(w[0], w[1], p)).fold(f64::INFINITY, f64::min);
        let has_seq = fix.stop_sequence.is_some();
        let k = kind(t.route_type);
        let c = counts.entry((k, has_seq)).or_default();
        c.total += 1;
        c.by_bucket[BUCKETS.iter().position(|(lim, _)| d <= *lim).unwrap()] += 1;
        if place_vehicle(&t.stops, fix).is_none() {
            c.hidden += 1;
        }
        if !has_seq {
            let age = now - fix.timestamp.unwrap_or(now);
            ages_all_noseq.push(age);
            if d > 150.0 {
                let ph = phase(tt, t, fix.timestamp.unwrap_or(now), now_dt.date_naive());
                *far.entry((k, ph, d > 300.0)).or_default() += 1;
                ages_far.push(age);
                if ph == Phase::Running {
                    samples.push((d, describe(trip_id, t, fix, d, age)));
                }
            }
        }
    }
    println!("spoj není v jízdním řádu: {unknown_trip}");

    println!("\n-- vzdálenost od přímkové trasy (počet vozů) --");
    println!("{:<10} {:<7} {:>6} {:>8} {:>8} {:>8} {:>8} {:>10}", "druh", "seq", "vozů", BUCKETS[0].1, BUCKETS[1].1, BUCKETS[2].1, BUCKETS[3].1, "skrytých");
    let mut sum = Counts::default();
    let mut sum_noseq = Counts::default();
    for ((k, has_seq), c) in &counts {
        println!(
            "{:<10} {:<7} {:>6} {:>8} {:>8} {:>8} {:>8} {:>10}",
            k,
            if *has_seq { "ano" } else { "ne" },
            c.total,
            c.by_bucket[0],
            c.by_bucket[1],
            c.by_bucket[2],
            c.by_bucket[3],
            c.hidden
        );
        for s in [&mut sum].into_iter().chain((!has_seq).then_some(&mut sum_noseq)) {
            s.total += c.total;
            s.hidden += c.hidden;
            for i in 0..4 {
                s.by_bucket[i] += c.by_bucket[i];
            }
        }
    }
    let pct = |a: usize, b: usize| a as f64 * 100.0 / b.max(1) as f64;
    println!(
        "\ncelkem {} vozů, bez seq {} ({:.1} %)",
        sum.total,
        sum_noseq.total,
        pct(sum_noseq.total, sum.total)
    );
    println!(
        "bez seq: 150–300 m {} ({:.1} % všech), >300 m {} ({:.1} % všech) → skryto v detailu spoje {} ({:.1} % všech)",
        sum_noseq.by_bucket[2],
        pct(sum_noseq.by_bucket[2], sum.total),
        sum_noseq.by_bucket[3],
        pct(sum_noseq.by_bucket[3], sum.total),
        sum.hidden,
        pct(sum.hidden, sum.total)
    );

    println!("\n-- vozy bez seq dál než 150 m: fáze spoje (150–300 m / >300 m) --");
    let mut phases: BTreeMap<(&str, Phase), (usize, usize)> = BTreeMap::new();
    for ((k, ph, over), n) in &far {
        let e = phases.entry((k, *ph)).or_default();
        if *over { e.1 += n } else { e.0 += n }
    }
    for ((k, ph), (mid, over)) in &phases {
        println!("{:<10} {:<26} {:>5} / {:>5}", k, ph.label(), mid, over);
    }

    for (name, ages) in [("bez seq, všechny", &mut ages_all_noseq), ("bez seq, >150 m", &mut ages_far)] {
        if ages.is_empty() {
            continue;
        }
        ages.sort_unstable();
        let q = |p: f64| ages[((ages.len() - 1) as f64 * p).round() as usize];
        println!("stáří polohy ({name}): p50 {} s, p90 {} s, max {} s", q(0.5), q(0.9), ages[ages.len() - 1]);
    }

    samples.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("\n-- nejvzdálenější vozy bez seq na cestě podle JŘ (k ruční kontrole na mapě) --");
    for (_, s) in samples.iter().take(12) {
        println!("{s}");
    }
}

fn describe(trip_id: &str, t: &TripInfo, fix: &VehicleFix, d: f64, age: i64) -> String {
    let first = t.stops[0];
    let to_first = pid_core::geo::haversine_m(fix.lat, fix.lon, first.0, first.1);
    format!(
        "  {:>5.0} m  linka {:<5} vůz {:<6} trip {:<22} GPS {:.5},{:.5}  od výchozí {:>5.0} m  stáří {} s",
        d,
        t.route,
        fix.label.as_deref().unwrap_or("?"),
        trip_id,
        fix.lat,
        fix.lon,
        to_first,
        age
    )
}
