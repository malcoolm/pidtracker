//! Připravená data pro testy v prohlížeči: jízdy a skript, který je vloží do úložiště aplikace.

use chrono::{DateTime, Duration, FixedOffset};
use pid_core::ride::{Ride, RideStatus};

/// Přihlášený uživatel v testech (bez tokenu: aplikace nikdy nesynchronizuje s Googlem).
pub const ME: &str = "tester@example.com";

/// Název DPP v jízdním řádu PID (převod na vozový park přes `data/vozovy-park-dopravci.csv`).
pub const DPP: &str = "Dopravní podnik hl. m. Prahy, akciová společnost";

/// Tramvaj 22 Malovanka (nástupiště A) → Národní třída (A) v jízdním řádu PID, asi 5 km
/// (GTFS `routes.txt` / `stops.txt`, ověřeno na spoji 22 z 11. 12. 2026).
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

/// Jízdy pro úpravu jízdy a typ vozu (AA, AC) a statistiky (R, S):
/// - tento týden přesně 1 jízda (`v3031`, DPP autobus 3031);
/// - minulý týden (před 7 dny) 3 jízdy: `tatra` (bez čísla, ruční typ), `spaces` (číslo z mezer)
///   a `km` (s `km_ride` skutečná 22 Malovanka → Národní třída, jinak běžná jízda);
/// - před 21 dny 2 další jízdy, celkem tedy 6; před 28 dny a dřív nic (prázdný týden, „0 km“).
pub fn feature_rides(now: DateTime<FixedOffset>, km_ride: Option<KmRide>) -> Vec<Ride> {
    let week_ago = now - Duration::days(7);
    let mut v3031 = ride("v3031", now - Duration::minutes(30), "Dejvická", "Bořislavka", "107", 3);
    v3031.vehicle = "3031".into();
    v3031.operator = DPP.into();
    let mut tatra = ride("tatra", week_ago, "Palmovka", "Florenc", "8", 0);
    tatra.vehicle_type = "Tatra T3".into();
    let mut spaces = ride("spaces", week_ago - Duration::hours(1), "Anděl", "Smíchovské nádraží", "12", 0);
    spaces.vehicle = "   ".into();
    let mut km = ride("km", week_ago - Duration::hours(2), "Malovanka", "Národní třída", "22", 0);
    if let Some(k) = km_ride {
        km.route_id = k.route_id;
        km.board_stop_id = k.board_stop_id;
        km.alight_stop_id = Some(k.alight_stop_id);
    }
    let older1 = ride("old1", now - Duration::days(21), "Můstek", "Muzeum", "A", 1);
    let older2 = ride("old2", now - Duration::days(21) - Duration::hours(1), "Karlovo náměstí", "Lazarská", "22", 0);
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
}
