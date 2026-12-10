// Integrační test: pád na neočekávaných datech je chyba testu, unwrap je v pořádku (#33).
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;

use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use chrono_tz::Tz;
use gtfs_prep::build_timetable;
use pid_core::time::TZ;
use pid_core::timetable::query::{DataStatus, DepartureSource, TimetableIndex};

fn index() -> TimetableIndex {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini");
    TimetableIndex::new(build_timetable(&dir, Utc.with_ymd_and_hms(2026, 10, 25, 12, 0, 0).unwrap()).unwrap())
}

fn prague(y: i32, m: u32, d: u32, h: u32, mi: u32) -> DateTime<Tz> {
    TZ.with_ymd_and_hms(y, m, d, h, mi, 0).unwrap()
}

fn group(ix: &TimetableIndex, name: &str) -> u32 {
    ix.search_groups(name, 1)[0].group
}

#[test]
fn nearby_finds_namesti_miru_not_ruska() {
    let ix = index();
    let g = ix.nearby_groups(50.07555, 14.43760, 20.0);
    assert_eq!(g[0].name, "Náměstí Míru");
    assert!(g.iter().all(|x| x.name != "Ruská"));
}

#[test]
fn nearby_falls_back_to_nearest_when_empty() {
    let g = index().nearby_groups(50.0790, 14.4200, 10.0);
    assert!(!g.is_empty() && g.len() <= 5);
    assert_eq!(g[0].name, "Muzeum");
}

#[test]
fn weekday_departures_in_window() {
    let ix = index();
    let g = group(&ix, "Náměstí Míru");
    let d = ix.departures(g, prague(2026, 10, 26, 7, 58), 5, 30);
    let lines: Vec<_> =
        d.iter().map(|x| (x.route_short_name.as_str(), x.time.format("%H:%M").to_string())).collect();
    assert_eq!(lines, vec![("22", "08:00".to_string()), ("22", "08:10".to_string())]);
    assert_eq!(d[0].headsign, "Nádraží Hostivař");
    assert_eq!(d[0].trip_gtfs_id, "T22b");
    assert_eq!(d[0].route_type, 0);
}

#[test]
fn holiday_uses_weekend_service() {
    let ix = index();
    assert!(ix.departures(group(&ix, "Náměstí Míru"), prague(2026, 10, 28, 7, 58), 5, 30).is_empty());
}

#[test]
fn night_trip_after_midnight() {
    let ix = index();
    let d = ix.departures(group(&ix, "Náměstí Míru"), prague(2026, 11, 1, 0, 5), 5, 30);
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].time.format("%Y-%m-%d %H:%M").to_string(), "2026-11-01 00:10");
}

#[test]
fn downstream_after_board() {
    let ix = index();
    let dep = &ix.departures(group(&ix, "Náměstí Míru"), prague(2026, 10, 26, 7, 58), 5, 30)[0];
    let s: Vec<_> = ix.downstream_stops(dep.trip, dep.stop, None, None).into_iter().map(|x| x.name).collect();
    assert_eq!(s, vec!["Jana Masaryka", "Ruská"]);
}

#[test]
fn downstream_sorted_by_distance_when_located() {
    let ix = index();
    let dep = &ix.departures(group(&ix, "Náměstí Míru"), prague(2026, 10, 26, 7, 58), 5, 30)[0];
    let s = ix.downstream_stops(dep.trip, dep.stop, Some(50.0701), Some(14.4499));
    assert_eq!(s[0].name, "Ruská");
    assert!(s[0].distance_m.unwrap() < 30.0);
}

#[test]
fn search_ignores_diacritics() {
    assert_eq!(index().search_groups("namesti mi", 5)[0].name, "Náměstí Míru");
    assert_eq!(index().search_groups("RUSK", 5)[0].name, "Ruská");
}

#[test]
fn search_routes_by_short_name() {
    let r = index().search_routes("22", 5);
    assert_eq!(r[0].1, "22");
    assert_eq!(r[0].2, 0);
}

#[test]
fn timetable_status_expiry() {
    let ix = index();
    let d = |m, dd| NaiveDate::from_ymd_opt(2026, m, dd).unwrap();
    assert_eq!(ix.status(d(10, 26)), DataStatus::Valid);
    assert_eq!(ix.status(d(11, 6)), DataStatus::ExpiringSoon { days_left: 1 });
    assert_eq!(ix.status(d(11, 8)), DataStatus::Expired);
}

#[test]
fn lookup_by_gtfs_ids() {
    let ix = index();
    let trip = ix.trip_by_gtfs_id("T22c").unwrap();
    assert_eq!(ix.tt.trips[trip as usize].gtfs_id, "T22c");
    let stop = ix.stop_by_gtfs_id("U1Z2P").unwrap();
    assert_eq!(ix.tt.stops[stop as usize].gtfs_id, "U1Z2P");
    assert_eq!(ix.tt.group_name(ix.group_of_stop(stop)), "Náměstí Míru");
    assert!(ix.trip_by_gtfs_id("nope").is_none());
    assert_eq!(ix.tt.stops[ix.group_first_stop(ix.group_of_stop(stop)) as usize].gtfs_id, "U1Z1P");
}

#[test]
fn next_per_direction_keeps_earliest() {
    use pid_core::timetable::query::next_per_direction;
    let ix = index();
    let d = ix.departures(group(&ix, "Náměstí Míru"), prague(2026, 10, 26, 7, 58), 5, 30);
    let n = next_per_direction(d);
    assert_eq!(n.len(), 1);
    assert_eq!(n[0].trip_gtfs_id, "T22b");
}

#[test]
fn next_day_service_before_midnight() {
    // Neděle 23:55: pondělní spoj kódovaný 00:05:00 (služba WD) musí být v okně +30 min.
    let ix = index();
    let d = ix.departures(group(&ix, "Náměstí Míru"), prague(2026, 10, 25, 23, 55), 5, 30);
    let ids: Vec<_> = d.iter().map(|x| x.trip_gtfs_id.as_str()).collect();
    assert!(ids.contains(&"T22m"), "{ids:?}");
    assert_eq!(d.iter().find(|x| x.trip_gtfs_id == "T22m").unwrap().time.format("%Y-%m-%d %H:%M").to_string(), "2026-10-26 00:05");
}

#[test]
fn departure_carries_operator() {
    let ix = index();
    let d = ix.departures(group(&ix, "Náměstí Míru"), prague(2026, 10, 26, 7, 58), 5, 30);
    assert_eq!(d[0].operator, "Dopravní podnik hl. m. Prahy, akciová společnost");
    assert_eq!(d[1].operator, "Testovací dopravce s.r.o.");
}

#[test]
fn board_rows_skip_departed_trip() {
    use pid_core::realtime::Delays;
    use pid_core::timetable::query::board_rows;
    let ix = index();
    let now = prague(2026, 10, 26, 8, 1);
    let d = ix.departures(group(&ix, "Náměstí Míru"), now, 15, 30);
    let (up, recent) = board_rows(d, &Delays::default(), now, 5);
    assert_eq!(up[0].dep.trip_gtfs_id, "T22c");
    assert_eq!(recent[0].dep.trip_gtfs_id, "T22b");
    assert_eq!(up[0].delay_s, None);
}

#[test]
fn board_rows_delayed_trip_is_upcoming() {
    use pid_core::realtime::Delays;
    use pid_core::timetable::query::board_rows;
    let ix = index();
    let now = prague(2026, 10, 26, 8, 1);
    let d = ix.departures(group(&ix, "Náměstí Míru"), now, 15, 30);
    let delays = Delays::from_pairs([("T22b", "U1Z2P", 120)]);
    let (up, recent) = board_rows(d, &delays, now, 5);
    assert_eq!(up[0].dep.trip_gtfs_id, "T22b");
    assert_eq!(up[0].delay_s, Some(120));
    assert_eq!(up[0].expected, prague(2026, 10, 26, 8, 2));
    assert!(recent.is_empty());
}

#[test]
fn departure_carries_stop_gtfs_id() {
    let ix = index();
    let d = ix.departures(group(&ix, "Náměstí Míru"), prague(2026, 10, 26, 7, 58), 5, 30);
    assert!(d.iter().any(|x| x.trip_gtfs_id == "T22b" && x.stop_gtfs_id == "U1Z2P"));
}

#[test]
fn metro_first_when_inaccurate() {
    let ix = index();
    // U Jana Masaryka (bez metra), Náměstí Míru se stanicí A je ~250 m.
    assert_eq!(ix.nearby_groups(50.0735, 14.4400, 400.0)[0].name, "Náměstí Míru");
    assert_eq!(ix.nearby_groups(50.0735, 14.4400, 20.0)[0].name, "Jana Masaryka");
}

#[test]
fn search_near_orders_equal_matches_by_distance() {
    let ix = index();
    let r = ix.search_groups_near("m", 5, Some((50.0755, 14.4375)));
    assert_eq!(r[0].name, "Muzeum");
    assert_eq!(r[1].name, "Náměstí Míru");
    assert!(r[1].distance_m < 50.0);
}

#[test]
fn search_near_empty_query_lists_nearest() {
    let r = index().search_groups_near("", 3, Some((50.0735, 14.4400)));
    assert_eq!(r[0].name, "Jana Masaryka");
    assert_eq!(r.len(), 3);
}

#[test]
fn search_diacritics_both_ways() {
    let ix = index();
    assert_eq!(ix.search_groups("RUS", 5)[0].name, "Ruská");
    assert_eq!(ix.search_groups("rusk", 5)[0].name, "Ruská");
    assert_eq!(ix.search_groups("Ruská", 5)[0].name, "Ruská");
    assert_eq!(ix.search_groups("náměstí", 5)[0].name, "Náměstí Míru");
}

#[test]
fn node_with_two_names_gives_two_groups() {
    // Uzel 1 má stanoviště „Náměstí Míru“ i „Jugoslávská“ (jako Můstek / Václavské náměstí v uzlu 1072).
    let ix = index();
    assert_eq!(ix.search_groups("jugo", 5)[0].name, "Jugoslávská");
    assert_eq!(ix.search_groups("namesti miru", 5)[0].name, "Náměstí Míru");
}

fn row(ix: &TimetableIndex, gtfs: &str, now: DateTime<Tz>) -> (Vec<pid_core::timetable::query::BoardRow>, Vec<pid_core::timetable::query::BoardRow>, pid_core::timetable::query::BoardRow) {
    use pid_core::realtime::Delays;
    use pid_core::timetable::query::board_rows;
    let d = ix.departures(group(ix, "Náměstí Míru"), now, 15, 30);
    let (up, recent) = board_rows(d, &Delays::default(), now, 5);
    let r = up.iter().chain(&recent).find(|r| r.dep.trip_gtfs_id == gtfs).unwrap().clone();
    (up, recent, r)
}

#[test]
fn pick_row_keeps_vanished_choice() {
    use pid_core::timetable::query::pick_row;
    let ix = index();
    let (_, _, chosen) = row(&ix, "T22b", prague(2026, 10, 26, 7, 59));
    // O 10 minut později T22b ze seznamů zmizel – výběr nesmí přeskočit na jiný spoj.
    let (up, recent, _) = row(&ix, "T22c", prague(2026, 10, 26, 8, 9));
    assert!(up.iter().chain(&recent).all(|r| r.dep.trip_gtfs_id != "T22b"));
    assert_eq!(pick_row(&up, &recent, Some(&chosen)).unwrap().dep.trip_gtfs_id, "T22b");
}

#[test]
fn pick_row_defaults_to_first_upcoming() {
    use pid_core::timetable::query::pick_row;
    let ix = index();
    let (up, recent, _) = row(&ix, "T22c", prague(2026, 10, 26, 8, 1));
    assert_eq!(pick_row(&up, &recent, None).unwrap().dep.trip_gtfs_id, "T22c");
}

#[test]
fn group_coords_of_first_stop() {
    let ix = index();
    let (lat, lon) = ix.group_coords(group(&ix, "Náměstí Míru"));
    assert!((lat - 50.0755).abs() < 1e-6 && (lon - 14.4375).abs() < 1e-6);
}

#[test]
fn trip_route_lists_all_stops() {
    let ix = index();
    let dep = &ix.departures(group(&ix, "Náměstí Míru"), prague(2026, 10, 26, 7, 58), 5, 30)[0];
    let r = ix.trip_route(dep);
    let names: Vec<_> = r.stops.iter().map(|s| s.name.as_str()).collect();
    let times: Vec<_> = r.stops.iter().map(|s| s.time.format("%H:%M").to_string()).collect();
    assert_eq!(names, vec!["Náměstí Míru", "Jana Masaryka", "Ruská"]);
    assert_eq!(times, vec!["08:00", "08:02", "08:05"]);
    assert_eq!(r.board, Some(0));
}

#[test]
fn night_trip_stops_after_midnight() {
    let ix = index();
    let dep = &ix.departures(group(&ix, "Náměstí Míru"), prague(2026, 11, 1, 0, 5), 5, 30)[0];
    let r = ix.trip_route(dep);
    let times: Vec<_> = r.stops.iter().map(|s| s.time.format("%H:%M").to_string()).collect();
    assert_eq!(times, vec!["00:10", "00:12", "00:15"]);
    assert!(r.stops.iter().all(|s| s.time.format("%Y-%m-%d").to_string() == "2026-11-01"));
}

#[test]
fn ride_route_from_delayed_boarding() {
    let ix = index();
    let dep = &ix.departures(group(&ix, "Náměstí Míru"), prague(2026, 10, 26, 7, 58), 5, 30)[0];
    // Nástup se zpožděním 3 min: čas jízdy neodpovídá přesně jízdnímu řádu.
    let r = ix.ride_route(&dep.trip_gtfs_id, &dep.stop_gtfs_id, prague(2026, 10, 26, 8, 3)).unwrap();
    assert_eq!(r, ix.trip_route(dep));
    assert_eq!(r.board, Some(0));
}

#[test]
fn ride_route_night_trip_after_midnight() {
    let ix = index();
    let dep = &ix.departures(group(&ix, "Náměstí Míru"), prague(2026, 11, 1, 0, 5), 5, 30)[0];
    let r = ix.ride_route(&dep.trip_gtfs_id, &dep.stop_gtfs_id, prague(2026, 11, 1, 0, 12)).unwrap();
    assert_eq!(r, ix.trip_route(dep));
}

#[test]
fn ride_route_unknown_or_far_off() {
    let ix = index();
    let dep = &ix.departures(group(&ix, "Náměstí Míru"), prague(2026, 10, 26, 7, 58), 5, 30)[0];
    assert!(ix.ride_route("nope", &dep.stop_gtfs_id, prague(2026, 10, 26, 8, 0)).is_none());
    assert!(ix.ride_route(&dep.trip_gtfs_id, "nope", prague(2026, 10, 26, 8, 0)).is_none());
    assert!(ix.ride_route(&dep.trip_gtfs_id, &dep.stop_gtfs_id, prague(2026, 10, 26, 13, 0)).is_none());
}

fn mini_plan(ix: &TimetableIndex) -> Vec<pid_core::timetable::router::Journey> {
    use pid_core::timetable::router::{JourneyQuery, TimeMode};
    let q = JourneyQuery {
        origins: ix.access_group(group(ix, "Muzeum")),
        target_group: group(ix, "Jana Masaryka"),
        mode: TimeMode::DepartAt,
        time: prague(2026, 10, 26, 7, 55),
        excluded: Vec::new(),
        buffer_s: 0,
    };
    ix.plan(&q, 1)
}

/// Jízdy spojení jako (spoj, nástup, výstup, odjezd, příjezd).
fn plan_rides(ix: &TimetableIndex, j: &pid_core::timetable::router::Journey) -> Vec<(String, String, String, String, String)> {
    use pid_core::timetable::router::Leg;
    j.legs
        .iter()
        .filter_map(|l| match *l {
            Leg::Ride { trip, board_stop, alight_stop, dep, arr, .. } => Some((
                ix.tt.trips[trip as usize].gtfs_id.clone(),
                ix.tt.stop_name(board_stop).to_string(),
                ix.tt.stop_name(alight_stop).to_string(),
                dep.format("%H:%M").to_string(),
                arr.format("%H:%M").to_string(),
            )),
            Leg::Walk { .. } => None,
        })
        .collect()
}

#[test]
fn plan_on_mini_feed() {
    // Bez pěších přestupů mezi uzly: metro A Muzeum 8:03 → Náměstí Míru 8:05, tram 22 v 8:10.
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini");
    let mut tt = build_timetable(&dir, Utc.with_ymd_and_hms(2026, 10, 25, 12, 0, 0).unwrap()).unwrap();
    tt.footpaths.iter_mut().for_each(Vec::clear);
    let ix = TimetableIndex::new(tt);
    let js = mini_plan(&ix);
    assert_eq!(js.len(), 1, "{js:#?}");
    let s = |x: &str| x.to_string();
    assert_eq!(
        plan_rides(&ix, &js[0]),
        vec![
            (s("TA1"), s("Muzeum"), s("Náměstí Míru"), s("08:03"), s("08:05")),
            (s("T22c"), s("Náměstí Míru"), s("Jana Masaryka"), s("08:10"), s("08:12")),
        ]
    );
    assert_eq!(js[0].transfers, 1);
    assert_eq!(js[0].arrive, prague(2026, 10, 26, 8, 12));
}

#[test]
fn plan_on_mini_feed_walks_when_faster() {
    // S footpaths je pěšky z Náměstí Míru (368 s) rychlejší než tram 22 v 8:10 → přestup se skryje.
    let ix = index();
    let js = mini_plan(&ix);
    assert_eq!(js.len(), 1, "{js:#?}");
    assert_eq!(plan_rides(&ix, &js[0])[0].0, "TA1");
    assert_eq!(js[0].transfers, 0);
    assert_eq!(js[0].arrive, TZ.with_ymd_and_hms(2026, 10, 26, 8, 11, 8).unwrap());
}
