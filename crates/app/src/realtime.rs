//! Realtime feed PID: číslo vozu a zpoždění (best effort, nikdy neblokuje záznam jízdy).

use gloo_net::http::Request;
use leptos::prelude::WithUntracked;
use pid_core::ride::fill_vehicle_details;
use pid_core::realtime::{Delays, POSITIONS_MAX_AGE_MS, TRIP_UPDATES_URL, VEHICLE_POSITIONS_URL, VehicleFix, parse_trip_delays, vehicle_fix, vehicle_for_trip};

use crate::state::AppState;
use crate::util::now_fixed;

/// Pokud jízda ještě nemá číslo vozu, zkusí ho najít podle spoje v realtime feedu.
/// Offline nebo bez shody nic nemění (číslo jde vždy zadat ručně).
pub async fn fill_vehicle(state: AppState, ride_id: String) {
    let Some(ride) = state.ride(&ride_id) else { return };
    if !ride.vehicle.is_empty() || ride.trip_id.is_empty() {
        return;
    }
    // Čerstvá sdílená poloha (#14) ušetří stažení ~500 kB feedu.
    let fresh = crate::positions::age_ms(state).is_some_and(|a| (0.0..POSITIONS_MAX_AGE_MS).contains(&a));
    let shared = fresh
        .then(|| state.positions.with_untracked(|p| p.as_ref()?.fixes.get(&ride.trip_id).cloned()))
        .flatten()
        .filter(|f| f.label.is_some());
    let fix = match shared {
        Some(f) => f,
        None => {
            let Ok(resp) = Request::get(VEHICLE_POSITIONS_URL).send().await else { return };
            if !resp.ok() {
                return;
            }
            let Ok(bytes) = resp.binary().await else { return };
            match vehicle_fix(&bytes, &ride.trip_id) {
                Some(f) => f,
                // Entita bez polohy: aspoň číslo vozu, výbava zůstane neznámá.
                None => {
                    let Some(v) = vehicle_for_trip(&bytes, &ride.trip_id) else { return };
                    VehicleFix { label: Some(v), lat: 0.0, lon: 0.0, stop_sequence: None, timestamp: None, equipment: Default::default(), vehicle_id: None }
                }
            }
        }
    };
    let Some(vehicle) = fix.label else { return };
    let fleet = crate::fleet_loader::ready(state).await;
    // Mezitím mohl uživatel číslo zadat ručně – to má přednost.
    let Some(mut current) = state.ride(&ride_id) else { return };
    if current.vehicle.is_empty() {
        current.vehicle = vehicle;
        // Výbava patří k vozu z feedu (#17).
        current.equipment = fix.equipment.to_tokens();
        state.rides.with_untracked(|all| fill_vehicle_details(&mut current, fleet.as_deref(), all, true));
        current.updated_at = now_fixed();
        state.save_ride(current);
    }
}

/// Aktuální zpoždění jedoucích spojů. Offline nebo chyba → `None`.
pub async fn fetch_delays() -> Option<Delays> {
    let resp = Request::get(TRIP_UPDATES_URL).send().await.ok()?;
    if !resp.ok() {
        return None;
    }
    let bytes = resp.binary().await.ok()?;
    Some(parse_trip_delays(&bytes))
}

