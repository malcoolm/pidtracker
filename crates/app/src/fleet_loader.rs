//! Načtení vozového parku `data/vozovy-park.json` (#18). Chybí-li (offline, build bez dat),
//! aplikace funguje jako dosud, jen bez typů vozů.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gloo_net::http::Request;
use leptos::prelude::*;
use leptos::task::spawn_local;
use pid_core::fleet::{Fleet, FleetFile};

use crate::state::AppState;

static IN_FLIGHT: AtomicBool = AtomicBool::new(false);

pub async fn load() -> Option<Arc<Fleet>> {
    let resp = Request::get("data/vozovy-park.json").send().await.ok()?;
    if !resp.ok() {
        return None;
    }
    let file: FleetFile = resp.json().await.ok()?;
    Some(Arc::new(Fleet::new(file)))
}

fn attempt(state: AppState) {
    if IN_FLIGHT.swap(true, Ordering::AcqRel) {
        return;
    }
    spawn_local(async move {
        let fleet = load().await;
        if fleet.is_some() {
            state.fleet.set(fleet);
        }
        state.fleet_loaded.set(true);
        IN_FLIGHT.store(false, Ordering::Release);
    });
}

/// Načte vozový park při startu; chybí-li, zkusí to znovu při návratu do popředí a při připojení.
pub fn install(state: AppState) {
    attempt(state);
    let retry = move || {
        if state.fleet.with_untracked(Option::is_none) {
            attempt(state);
        }
    };
    crate::interop::on_visible(retry);
    crate::interop::on_online(retry);
}

/// Vozový park, jakmile skončí první pokus o načtení (nejvýš 10 s); jinak `None`.
pub async fn ready(state: AppState) -> Option<Arc<Fleet>> {
    for _ in 0..50 {
        if state.fleet_loaded.get_untracked() {
            break;
        }
        gloo_timers::future::TimeoutFuture::new(200).await;
    }
    state.fleet.get_untracked()
}
