//! Připravená data pro testy v prohlížeči: jízdy a skript, který je vloží do úložiště aplikace.

use chrono::{DateTime, Duration, FixedOffset};
use pid_core::ride::{Ride, RideStatus};

/// Přihlášený uživatel v testech (bez tokenu: aplikace nikdy nesynchronizuje s Googlem).
pub const ME: &str = "tester@example.com";

/// Název DPP v jízdním řádu PID (převod na vozový park přes `data/vozovy-park-dopravci.csv`).
pub const DPP: &str = "Dopravní podnik hl. m. Prahy, akciová společnost";

/// Tramvaj 22 Malovanka (nástupiště A) → Národní třída (A) v jízdním řádu PID, asi 5 km
/// (GTFS `routes.txt` / `stops.txt`, ověřeno na spoji 22 z 11. 12. 2026). Když test kilometrů
/// selže po změně jízdního řádu, najdi nová id v `.gtfs/feed/stops.txt` a `stop_times.txt`.
pub fn km_ride() -> KmRide {
    KmRide { route_id: "L22".into(), board_stop_id: "U362Z1P".into(), alight_stop_id: "U539Z1P".into() }
}

/// Jízda tramvají 22 Malovanka → Národní třída s GTFS id z jízdního řádu PID (kilometry, R).
pub struct KmRide {
    pub route_id: String,
    pub board_stop_id: String,
    pub alight_stop_id: String,
}

fn ride(id: &str, board: DateTime<FixedOffset>, from: &str, to: &str, route: &str, route_type: u16) -> Ride {
    Ride {
        id: id.into(),
        person: ME.into(),
        board_stop_id: format!("e2e-{id}-a"),
        board_stop_name: from.into(),
        route_id: format!("L{route}"),
        route_short_name: route.into(),
        route_type: Some(route_type),
        headsign: "Test".into(),
        trip_id: String::new(),
        pattern_id: None,
        board_time: board,
        alight_stop_id: Some(format!("e2e-{id}-b")),
        alight_stop_name: Some(to.into()),
        alight_time: Some(board + Duration::minutes(20)),
        board_lat: None,
        board_lon: None,
        alight_lat: None,
        alight_lon: None,
        status: RideStatus::Done,
        deleted: false,
        created_at: board,
        updated_at: board,
        app_version: "e2e".into(),
        data_version: "e2e".into(),
        vehicle: String::new(),
        operator: String::new(),
        license_plate: String::new(),
        note: String::new(),
        equipment: String::new(),
        vehicle_type: String::new(),
    }
}

/// Dopravce s nejednoznačným číslem 8851 (#48).
pub const ARRIVA_CITY: &str = "ARRIVA CITY a.s.";

/// Druhý dopravce s vozem 8002 (u DPP je 8002 Mercedes-Benz Tourismo RHD, tady Iveco Crossway
/// LE LINE 12M). Po obnově vozového parku ověř, že oba vozy jsou pořád v provozu (`zar`).
pub const EKOSERVIS: &str = "EKOSERVIS TRANSPEED, a.s.";

/// Autobusové jízdy s vozy pro kontrolní bod AC (#40), včera dopoledne, bez ručního typu:
/// `v109` (DPP 109 = SOR TNS 18 z roku 2022, ne historický Ringhoffer) a `a8002`/`b8002`
/// (stejné číslo u DPP a u dopravce `EKOSERVIS`).
pub fn vehicle_rides(now: DateTime<FixedOffset>) -> Vec<Ride> {
    let base = (now - Duration::days(1))
        .date_naive()
        .and_hms_opt(9, 0, 0)
        .and_then(|t| t.and_local_timezone(*now.offset()).single())
        .expect("platný čas");
    [("v109", "Florenc", "109", DPP), ("a8002", "Hradčanská", "8002", DPP), ("b8002", "Karlovo náměstí", "8002", EKOSERVIS)]
        .iter()
        .enumerate()
        .map(|(i, (id, from, vehicle, operator))| {
            let mut r = ride(id, base + Duration::hours(i as i64), from, "Cíl", "136", 3);
            r.vehicle = (*vehicle).into();
            r.operator = (*operator).into();
            r
        })
        .collect()
}

/// Autobusové jízdy DPP pro výběr vozu (#48), předevčírem dopoledne, bez ručního typu a SPZ:
/// `c5002` (5002 = provozní SOR NB 18 `7AC 3380` a historická Tatra T1 z roku 1952) a `c4117`
/// (4117 = Iveco Streetway 12M v dílnách a provozní metro Siemens M1A.1). Po obnově vozového
/// parku ověř, že obě čísla mají pořád tyto dvojice vozů. `c8851` (ARRIVA CITY 8851 = dva provozní
/// autobusy z roku 2014, bez předvolby) – po obnově ověř, že je číslo pořád nejednoznačné
/// (výpis `cargo xtask vozovy-park`). `c4117x` (4117 bez druhu dopravy, dříve vybraný Iveco
/// Streetway 12M `1AD K300`) pro změnu čísla na 4161 (provozní metro Siemens M1B.1 a Iveco
/// Streetway 12M v dílnách).
pub fn choice_rides(now: DateTime<FixedOffset>) -> Vec<Ride> {
    let base = (now - Duration::days(2))
        .date_naive()
        .and_hms_opt(9, 0, 0)
        .and_then(|t| t.and_local_timezone(*now.offset()).single())
        .expect("platný čas");
    [("c5002", "Náměstí Míru", "5002", DPP), ("c4117", "Muzeum", "4117", DPP), ("c8851", "Hostivař", "8851", ARRIVA_CITY), ("c4117x", "Želivského", "4117", DPP)]
        .iter()
        .enumerate()
        .map(|(i, (id, from, vehicle, operator))| {
            let mut r = ride(id, base + Duration::hours(i as i64), from, "Cíl", "135", 3);
            r.vehicle = (*vehicle).into();
            r.operator = (*operator).into();
            if *id == "c4117x" {
                r.route_type = None;
                r.vehicle_type = "Iveco Streetway 12M".into();
                r.license_plate = "1AD K300".into();
            }
            r
        })
        .collect()
}

/// 40 jízd `h0`–`h39`, jedna denně zpětně od včerejška 7:00 (#49: posun v dlouhé Historii).
pub fn history_rides(now: DateTime<FixedOffset>) -> Vec<Ride> {
    let yesterday_7 = (now - Duration::days(1))
        .date_naive()
        .and_hms_opt(7, 0, 0)
        .and_then(|t| t.and_local_timezone(*now.offset()).single())
        .expect("platný čas");
    (0..40)
        .map(|i| ride(&format!("h{i}"), yesterday_7 - Duration::days(i), &format!("Zastávka {i}"), &format!("Cíl {i}"), "22", 0))
        .collect()
}

/// `n` jízd pro měření rychlosti (#51): 3 denně zpětně od včerejška; každá třetí je skutečná
/// 22 Malovanka → Národní třída (statistiky počítají vzdálenost), ostatní mají vymyšlená id.
pub fn many_rides(now: DateTime<FixedOffset>, n: usize) -> Vec<Ride> {
    let base = (now - Duration::days(1))
        .date_naive()
        .and_hms_opt(8, 0, 0)
        .and_then(|t| t.and_local_timezone(*now.offset()).single())
        .expect("platný čas");
    (0..n)
        .map(|i| {
            let t = base - Duration::days((i / 3) as i64) + Duration::hours(3 * (i % 3) as i64);
            let mut r = ride(&format!("p{i}"), t, &format!("Zastávka {i}"), &format!("Cíl {i}"), "22", 0);
            if i % 3 == 0 {
                let k = km_ride();
                r.route_id = k.route_id;
                r.board_stop_id = k.board_stop_id;
                r.alight_stop_id = Some(k.alight_stop_id);
            }
            r
        })
        .collect()
}

/// Začátek ISO týdne `now` (pondělí 0:00) v pražském čase: statistiky aplikace počítají týdny
/// v Praze, proto se jízdy kotví k němu, ne k „před 7 dny“ (pondělí po půlnoci, změna času).
fn prague_week_start(now: DateTime<FixedOffset>) -> DateTime<FixedOffset> {
    use chrono::{Datelike, TimeZone};
    let d = now.with_timezone(&pid_core::time::TZ).date_naive();
    let monday = d - Duration::days(i64::from(d.weekday().num_days_from_monday()));
    pid_core::time::TZ
        .from_local_datetime(&monday.and_hms_opt(0, 0, 0).expect("platný čas"))
        .earliest()
        .expect("pondělní půlnoc existuje")
        .fixed_offset()
}

/// Středa 12:00 (pražský čas) týdne o `weeks` zpět, minus `hours` hodin.
fn past_week(week_start: DateTime<FixedOffset>, weeks: i64, hours: i64) -> DateTime<FixedOffset> {
    use chrono::TimeZone;
    let wed = (week_start.with_timezone(&pid_core::time::TZ).date_naive()) - Duration::days(7 * weeks) + Duration::days(2);
    pid_core::time::TZ
        .from_local_datetime(&wed.and_hms_opt(12, 0, 0).expect("platný čas"))
        .earliest()
        .expect("poledne existuje")
        .fixed_offset()
        - Duration::hours(hours)
}

/// Jízdy pro úpravu jízdy a typ vozu (AA, AC) a statistiky (R, S), týdny v pražském čase:
/// - tento týden přesně 1 jízda (`v3031`, DPP autobus 3031), mezi začátkem týdne a `now`;
/// - minulý týden (středa) 3 jízdy: `tatra` (bez čísla, ruční typ), `spaces` (číslo z mezer)
///   a `km` (s `km_ride` skutečná 22 Malovanka → Národní třída, jinak běžná jízda);
/// - před 3 týdny 2 další jízdy, celkem tedy 6; před 2 týdny a před 4+ týdny nic („0 km“).
pub fn feature_rides(now: DateTime<FixedOffset>, km_ride: Option<KmRide>) -> Vec<Ride> {
    let week_start = prague_week_start(now);
    let this_week = week_start + (now - week_start) / 2;
    let mut v3031 = ride("v3031", this_week, "Dejvická", "Bořislavka", "107", 3);
    v3031.vehicle = "3031".into();
    v3031.operator = DPP.into();
    let mut tatra = ride("tatra", past_week(week_start, 1, 0), "Palmovka", "Florenc", "8", 0);
    tatra.vehicle_type = "Tatra T3".into();
    let mut spaces = ride("spaces", past_week(week_start, 1, 1), "Anděl", "Smíchovské nádraží", "12", 0);
    spaces.vehicle = "   ".into();
    let mut km = ride("km", past_week(week_start, 1, 2), "Malovanka", "Národní třída", "22", 0);
    if let Some(k) = km_ride {
        km.route_id = k.route_id;
        km.board_stop_id = k.board_stop_id;
        km.alight_stop_id = Some(k.alight_stop_id);
    }
    let older1 = ride("old1", past_week(week_start, 3, 0), "Můstek", "Muzeum", "A", 1);
    let older2 = ride("old2", past_week(week_start, 3, 1), "Karlovo náměstí", "Lazarská", "22", 0);
    vec![v3031, tatra, spaces, km, older1, older2]
}

/// Tělo pro `Safari::exec_async`: zapíše `pt.me` a nahradí jízdy v IndexedDB aplikace.
/// Databázi zakládá stejně jako aplikace (`crates/app/src/storage.rs`): verze 1, úložiště
/// `rides` i `outbox` s klíčem `id`, jinak by aplikace při ukládání padala.
pub fn seed_script(me: &str, rides: &[Ride]) -> String {
    let rides = serde_json::to_string(rides).expect("jízdy jdou serializovat");
    let me = serde_json::to_string(me).expect("řetězec");
    format!(
        r#"localStorage.setItem('pt.me', {me});
const rides = {rides};
const req = indexedDB.open('pidtracker', 1);
req.onupgradeneeded = () => {{
  const db = req.result;
  db.createObjectStore('rides', {{ keyPath: 'id' }});
  db.createObjectStore('outbox', {{ keyPath: 'id' }});
}};
req.onerror = () => done('chyba: ' + req.error);
req.onsuccess = () => {{
  const db = req.result;
  const tx = db.transaction(['rides', 'outbox'], 'readwrite');
  tx.objectStore('outbox').clear();
  const st = tx.objectStore('rides');
  st.clear();
  for (const r of rides) st.put(r);
  tx.oncomplete = () => {{ db.close(); done('ok'); }};
  tx.onerror = () => done('chyba: ' + tx.error);
}};"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn now() -> chrono::DateTime<chrono::FixedOffset> {
        chrono::FixedOffset::east_opt(3600).unwrap().with_ymd_and_hms(2026, 12, 11, 12, 0, 0).unwrap()
    }

    #[test]
    fn seed_rides_roundtrip_as_ride() {
        let rides = history_rides(now());
        assert_eq!(rides.len(), 40);
        let json = serde_json::to_string(&rides).unwrap();
        let back: Vec<Ride> = serde_json::from_str(&json).unwrap();
        assert_eq!(back, rides);
    }

    #[test]
    fn feature_rides_cover_checkpoints() {
        let r = feature_rides(now(), None);
        assert!(r.iter().any(|x| x.vehicle == "3031" && x.operator == DPP));
        assert!(r.iter().any(|x| x.vehicle.is_empty() && x.vehicle_type == "Tatra T3"));
        assert!(r.iter().any(|x| x.vehicle == "   "));
        assert!(r.len() >= 5);
    }

    #[test]
    fn seed_script_creates_both_stores() {
        let s = seed_script(ME, &[]);
        assert!(s.contains("'rides'") && s.contains("'outbox'") && s.contains("keyPath"));
        assert!(s.contains("pt.me"));
    }

    /// Týden jízdy (ISO, v pražském čase jako statistiky aplikace) relativně k týdnu `now`.
    fn week_offset(now: DateTime<FixedOffset>, r: &Ride) -> i64 {
        use chrono::Datelike;
        let monday = |t: DateTime<FixedOffset>| {
            let d = t.with_timezone(&pid_core::time::TZ).date_naive();
            d - chrono::Duration::days(i64::from(d.weekday().num_days_from_monday()))
        };
        (monday(r.board_time) - monday(now)).num_days() / 7
    }

    #[test]
    fn feature_rides_weeks_stable_on_monday_after_midnight_and_dst() {
        // Pondělí 0:30 Praha (zimní čas) a týden po přechodu na letní čas.
        for now in [
            chrono::FixedOffset::east_opt(3600).unwrap().with_ymd_and_hms(2026, 12, 14, 0, 30, 0).unwrap(),
            chrono::FixedOffset::east_opt(7200).unwrap().with_ymd_and_hms(2027, 4, 5, 0, 10, 0).unwrap(),
            chrono::FixedOffset::east_opt(0).unwrap().with_ymd_and_hms(2026, 12, 13, 23, 40, 0).unwrap(),
        ] {
            let r = feature_rides(now, Some(km_ride()));
            let weeks: Vec<(String, i64)> = r.iter().map(|x| (x.id.clone(), week_offset(now, x))).collect();
            let w = |id: &str| weeks.iter().find(|(i, _)| i == id).unwrap().1;
            assert_eq!(w("v3031"), 0, "{now}: {weeks:?}");
            for id in ["tatra", "spaces", "km"] {
                assert_eq!(w(id), -1, "{now} {id}: {weeks:?}");
            }
            for id in ["old1", "old2"] {
                assert_eq!(w(id), -3, "{now} {id}: {weeks:?}");
            }
            assert!(r.iter().all(|x| x.board_time <= now), "{now}: jízda v budoucnu");
        }
    }

    #[test]
    fn many_rides_count_and_ids() {
        let r = many_rides(now(), 500);
        assert_eq!(r.len(), 500);
        let ids: std::collections::HashSet<_> = r.iter().map(|x| x.id.clone()).collect();
        assert_eq!(ids.len(), 500);
        assert!(r.iter().filter(|x| x.board_stop_id == "U362Z1P").count() >= 150, "každá třetí jízda se skutečnou vzdáleností");
        assert!(r.iter().all(|x| x.board_time < now()));
    }

    #[test]
    fn choice_rides_are_dpp_buses_without_type() {
        let r = choice_rides(now());
        assert_eq!(r.iter().map(|x| x.vehicle.as_str()).collect::<Vec<_>>(), ["5002", "4117", "8851", "4117"]);
        assert_eq!(r[2].operator, ARRIVA_CITY);
        assert!(r[..3].iter().all(|x| x.route_type == Some(3) && x.vehicle_type.is_empty() && x.license_plate.is_empty()));
        assert_eq!((r[3].route_type, r[3].vehicle_type.as_str(), r[3].license_plate.as_str()), (None, "Iveco Streetway 12M", "1AD K300"));
        assert!(r.iter().all(|x| x.board_time < now()));
    }

    #[test]
    fn vehicle_rides_for_checkpoint_ac() {
        let r = vehicle_rides(now());
        let find = |v: &str, op: &str| r.iter().find(|x| x.vehicle == v && x.operator == op).cloned();
        assert!(find("109", DPP).is_some());
        assert!(find("8002", DPP).is_some());
        assert!(find("8002", EKOSERVIS).is_some());
        let ids: std::collections::HashSet<_> = r.iter().map(|x| x.id.clone()).collect();
        assert_eq!(ids.len(), r.len());
        assert!(r.iter().all(|x| x.board_time < now() && x.vehicle_type.is_empty() && x.route_type == Some(3)));
        let stops: std::collections::HashSet<_> = r.iter().map(|x| x.board_stop_name.clone()).collect();
        assert_eq!(stops.len(), r.len(), "nástupní zastávky odliší řádky v Historii");
    }
}
