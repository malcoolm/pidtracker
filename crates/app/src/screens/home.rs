//! Úvodní obrazovka: vyhledání spojení a nová jízda, nebo probíhající jízda s tlačítkem Výstup.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gloo_timers::future::TimeoutFuture;
use leptos::prelude::*;
use leptos::task::spawn_local;
use pid_core::realtime::{Delays, NEXT_STOPS, eta_text, next_stops, place_now};
use pid_core::ride::{Ride, change_vehicle};
use pid_core::timetable::query::{DelayKind, time_display};

use crate::components::{DataBanner, RouteBadge, ride_color};
use crate::screens::Search;
use crate::season::XmasScene;
use crate::state::{AppState, Screen};
use crate::util::{hhmm, local, now, now_fixed, page_hidden};

/// Jak často se během jízdy stahuje zpoždění (#26): ~1,3 MB na stažení, proto ne po minutě
/// jako u odjezdů.
const DELAYS_REFRESH_MS: u32 = 120_000;
/// Jak často se přepočítají příští zastávky (poloha vozu se odhaduje i mezi staženími).
const NEXT_TICK_MS: u32 = 5_000;

#[component]
pub fn Home() -> impl IntoView {
    let state = expect_context::<AppState>();
    view! {
        <DataBanner />
        {move || match state.current_ride() {
            Some(ride) => view! { <Running ride=ride /> }.into_any(),
            None => view! { <Idle /> }.into_any(),
        }}
    }
}

#[component]
fn Idle() -> impl IntoView {
    view! {
        <section class="home">
            <Search />
            <XmasScene />
            <NewRideFab />
        </section>
    }
}

/// Obrazovka Spojení z menu: během probíhající jízdy bez tlačítka Nová jízda.
#[component]
pub fn SearchScreen() -> impl IntoView {
    let state = expect_context::<AppState>();
    view! {
        <DataBanner />
        <section class="home">
            <Search />
            <XmasScene />
            <Show when=move || state.current_ride().is_none()>
                <NewRideFab />
            </Show>
        </section>
    }
}

#[component]
fn NewRideFab() -> impl IntoView {
    let state = expect_context::<AppState>();
    view! {
        <button class="fab" on:click=move |_| state.screen.set(Screen::Board { group: None })>"＋ Nová jízda"</button>
    }
}

#[component]
fn Running(ride: Ride) -> impl IntoView {
    let state = expect_context::<AppState>();
    let elapsed = RwSignal::new(String::new());
    let alive = RwSignal::new(true);
    let board_time = ride.board_time;
    let tick = move || {
        let secs = (now_fixed() - board_time).num_seconds().max(0);
        elapsed.set(if secs >= 3600 {
            format!("{}:{:02}:{:02}", secs / 3600, secs % 3600 / 60, secs % 60)
        } else {
            format!("{:02}:{:02}", secs / 60, secs % 60)
        });
    };
    tick();
    spawn_local(async move {
        while alive.try_get_untracked().unwrap_or(false) {
            TimeoutFuture::new(1_000).await;
            if alive.try_get_untracked().unwrap_or(false) {
                tick();
            }
        }
    });
    on_cleanup(move || {
        let _ = alive.try_set(false);
    });

    let confirm_cancel = RwSignal::new(false);
    let cancel_ride = {
        let ride = ride.clone();
        move |_| {
            if !confirm_cancel.get() {
                confirm_cancel.set(true);
                return;
            }
            let mut r = ride.clone();
            r.deleted = true;
            r.updated_at = now_fixed();
            state.save_ride(r);
            state.set_active_ride(None);
            state.show_toast("Jízda zrušena");
        }
    };
    let color = ride_color(&state, &ride);

    view! {
        <section class="running">
            <div class="running-head">
                <RouteBadge name=ride.route_short_name.clone() color=color />
                <span class="headsign">{(!ride.headsign.is_empty()).then(|| format!("→ {}", ride.headsign))}</span>
            </div>
            <p class="from">"Z " <strong>{ride.board_stop_name.clone()}</strong> " v " {hhmm(&ride.board_time)}</p>
            <p class="elapsed">{move || elapsed.get()}</p>
            <NextStops ride=ride.clone() />
            <label class="vehicle">"Číslo vozu"
                <input type="text" inputmode="numeric" placeholder="např. 9355"
                    prop:value=ride.vehicle.clone()
                    on:change={
                        let id = ride.id.clone();
                        move |ev| {
                            if let Some(mut r) = state.ride(&id) {
                                let vehicle = event_target_value(&ev).trim().to_string();
                                if vehicle == r.vehicle {
                                    return;
                                }
                                let fleet = state.fleet.get_untracked();
                                state.rides.with_untracked(|all| change_vehicle(&mut r, &vehicle, false, all, fleet.as_deref()));
                                r.updated_at = now_fixed();
                                state.save_ride(r);
                            }
                        }
                    } />
            </label>
            <p class="muted small">{
                let id = ride.id.clone();
                move || {
                    let fleet = state.fleet.get();
                    // Typ a ikony výbavy (#18, #27); obnoví se po uložení výbavy z feedu.
                    state.ride(&id).and_then(|r| {
                        let info = pid_core::fleet::vehicle_info(&r, fleet.as_deref());
                        pid_core::fleet::running_label(info.as_ref(), &r.equipment)
                    })
                }
            }</p>
            <label class="vehicle">"SPZ"
                <input type="text" autocapitalize="characters" placeholder="např. 1AB 2345"
                    prop:value={
                        let id = ride.id.clone();
                        move || state.ride(&id).map(|r| r.license_plate).unwrap_or_default()
                    }
                    on:change={
                        let id = ride.id.clone();
                        move |ev| {
                            if let Some(mut r) = state.ride(&id) {
                                r.license_plate = event_target_value(&ev).trim().to_string();
                                r.updated_at = now_fixed();
                                state.save_ride(r);
                            }
                        }
                    } />
            </label>
            <div class="actions">
                <button class="primary huge" on:click=move |_| state.screen.set(Screen::Alight)>"Výstup"</button>
                <button class="link danger" on:click=cancel_ride>
                    {move || if confirm_cancel.get() { "Opravdu zrušit? Klepněte znovu" } else { "Zrušit jízdu" }}
                </button>
            </div>
            <XmasScene />
        </section>
    }
}

/// Řádek bloku příštích zastávek.
#[derive(Clone, PartialEq)]
struct NextRow {
    name: String,
    scheduled: String,
    actual: Option<String>,
    kind: DelayKind,
    eta: String,
    terminal: bool,
}

/// Příští 3 zastávky probíhající jízdy (#26): čas z jízdního řádu, skutečný čas se zpožděním
/// a za jak dlouho tam vůz bude. Bez jízdního řádu nebo spoje (ruční jízda) se nezobrazí.
#[component]
fn NextStops(ride: Ride) -> impl IntoView {
    let state = expect_context::<AppState>();
    if ride.trip_id.is_empty() || ride.board_stop_id.is_empty() {
        return ().into_any();
    }
    let trip_id = ride.trip_id.clone();
    let board_stop_id = ride.board_stop_id.clone();
    let board_time = local(&ride.board_time);
    let route = Memo::new(move |_| state.tt.get().index().and_then(|ix| ix.ride_route(&trip_id, &board_stop_id, board_time)));

    let delays = RwSignal::new(Delays::default());
    let now_s = RwSignal::new(now().timestamp());
    crate::positions::subscribe(state);
    let alive = Arc::new(AtomicBool::new(true));
    {
        let flag = alive.clone();
        on_cleanup(move || flag.store(false, Ordering::Relaxed));
    }
    // Hodiny pro přepočet; na pozadí stojí.
    {
        let alive = alive.clone();
        spawn_local(async move {
            loop {
                TimeoutFuture::new(NEXT_TICK_MS).await;
                if !alive.load(Ordering::Relaxed) {
                    break;
                }
                if !page_hidden() {
                    now_s.set(now().timestamp());
                }
            }
        });
    }
    // Zpoždění jen, když je aplikace vidět.
    {
        let alive = alive.clone();
        spawn_local(async move {
            loop {
                if !page_hidden() {
                    let fetched = crate::realtime::fetch_delays().await;
                    if !alive.load(Ordering::Relaxed) {
                        break;
                    }
                    if let Some(d) = fetched {
                        delays.set(d);
                    }
                }
                TimeoutFuture::new(DELAYS_REFRESH_MS).await;
                if !alive.load(Ordering::Relaxed) {
                    break;
                }
            }
        });
    }
    // Návrat z pozadí: hned přepočítat a stáhnout čerstvá zpoždění.
    Effect::new(move |prev: Option<u32>| {
        let n = state.foreground.get();
        if prev.is_some_and(|p| p != n) {
            now_s.set(now().timestamp());
            let alive = alive.clone();
            spawn_local(async move {
                let fetched = crate::realtime::fetch_delays().await;
                if alive.load(Ordering::Relaxed) && let Some(d) = fetched {
                    delays.set(d);
                }
            });
        }
        n
    });

    let trip_id = ride.trip_id.clone();
    let rows = Memo::new(move |_| {
        let now_ts = now_s.get();
        route.with(|r| {
            let Some(r) = r else { return Vec::new() };
            let Some(board) = r.board else { return Vec::new() };
            let delay_at = |gtfs_id: &str| delays.with(|d| d.at(&trip_id, gtfs_id));
            let stop_times: Vec<i64> =
                r.stops.iter().map(|s| s.time.timestamp() + i64::from(delay_at(&s.gtfs_id).unwrap_or(0))).collect();
            let coords: Vec<(f64, f64)> = r.stops.iter().map(|s| (s.lat, s.lon)).collect();
            let fix = state.positions.with(|p| p.as_ref().and_then(|p| p.fixes.get(&trip_id).cloned()));
            let place = place_now(&coords, &stop_times, fix.as_ref(), now_ts);
            let at = now();
            next_stops(place, &stop_times, board, now_ts, NEXT_STOPS)
                .into_iter()
                .map(|n| {
                    let s = &r.stops[n.index];
                    let t = time_display(s.time, delay_at(&s.gtfs_id), at);
                    NextRow {
                        name: s.name.clone(),
                        scheduled: t.scheduled,
                        actual: t.actual,
                        kind: t.kind,
                        eta: if n.here { "teď".to_string() } else { eta_text(stop_times[n.index], now_ts) },
                        terminal: n.index + 1 == r.stops.len(),
                    }
                })
                .collect()
        })
    });

    view! {
        <Show when=move || rows.with(|r| !r.is_empty())>
            <ol class="next-stops" aria-label="Příští zastávky">
                {move || rows.get().into_iter().map(|r| {
                    let class = match r.kind {
                        DelayKind::Late => "actual late",
                        DelayKind::Early => "actual early",
                        _ => "",
                    };
                    view! {
                        <li>
                            <span class="ns-name">
                                {r.name}
                                {r.terminal.then(|| view! { <small>"konečná"</small> })}
                            </span>
                            <span class="dep-time ns-time">
                                {match r.actual {
                                    Some(a) => view! { <s class="sched">{r.scheduled}</s>" "<b class=class>{a}</b> }.into_any(),
                                    None => view! { <b>{r.scheduled}</b> }.into_any(),
                                }}
                            </span>
                            <span class="ns-eta">{r.eta}</span>
                        </li>
                    }
                }).collect_view()}
            </ol>
        </Show>
    }
    .into_any()
}
