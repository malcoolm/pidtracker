//! Detail jízdy: úprava (jen vlastní jízdy), ukončení, smazání.

use chrono::{DateTime, FixedOffset, NaiveDateTime, TimeZone};
use leptos::prelude::*;
use pid_core::ride::{Equipment, Ride, RideStatus, RouteKind, apply_typed_type, change_vehicle, fill_vehicle_details};
use pid_core::time::TZ;
use pid_core::timetable::query::{DepartureSource, TimetableIndex};

use crate::components::{RouteBadge, VehicleTypeInfo, ride_color};
use crate::state::{AppState, Screen};
use crate::stop_input::StopInput;
use crate::util::{duration_label, local, now_fixed};

const INPUT_FMT: &str = "%Y-%m-%dT%H:%M";

fn to_input(t: &DateTime<FixedOffset>) -> String {
    local(t).format(INPUT_FMT).to_string()
}

fn from_input(s: &str) -> Option<DateTime<FixedOffset>> {
    let naive = NaiveDateTime::parse_from_str(s, INPUT_FMT).ok()?;
    TZ.from_local_datetime(&naive).earliest().map(|t| t.fixed_offset())
}

/// „♿ bezbariérový · ❄ klimatizace · 🔌 bez USB nabíječek“ z uložené výbavy (#17); neznámá → `None`.
fn equipment_text(tokens: &str) -> Option<String> {
    let lines = Equipment::from_tokens(tokens).lines_cs();
    (!lines.is_empty()).then(|| lines.join(" · "))
}

/// Linka z formuláře v jízdním řádu při přesné shodě názvu: (id linky, druh dopravy GTFS).
fn exact_route(ix: Option<&TimetableIndex>, line: &str) -> Option<(String, u16)> {
    ix?.search_routes(line, 5).into_iter().find(|x| x.1 == line).map(|(id, _, t)| (id, t))
}

/// Druh dopravy, který jízda dostane při uložení: z nové linky v jízdním řádu, jinak z volby
/// „Typ dopravy“; nezměněná linka z jízdního řádu si nechá svůj.
fn route_type_on_save(original: &Ride, line: &str, ix: Option<&TimetableIndex>, kind: Option<u16>) -> Option<u16> {
    if line != original.route_short_name {
        exact_route(ix, line).map_or(kind, |(_, t)| Some(t))
    } else if original.route_id.is_empty() {
        kind
    } else {
        original.route_type
    }
}

#[component]
pub fn Edit(id: String) -> impl IntoView {
    let state = expect_context::<AppState>();
    let Some(ride) = state.ride(&id) else {
        return view! { <p>"Jízda nenalezena."</p> }.into_any();
    };
    let editable = state.me.get_untracked().is_some_and(|me| ride.can_edit(&me));
    if !editable {
        return view! { <ReadOnly ride=ride /> }.into_any();
    }

    let board_stop = RwSignal::new(ride.board_stop_name.clone());
    let alight_stop = RwSignal::new(ride.alight_stop_name.clone().unwrap_or_default());
    let line = RwSignal::new(ride.route_short_name.clone());
    let vehicle = RwSignal::new(ride.vehicle.clone());
    let plate = RwSignal::new(ride.license_plate.clone());
    // Typ vozu (#38): předvyplněný zobrazovaným typem; uloží se jen změněný.
    // Vozový park se mohl načíst až po otevření úpravy: předvyplnit znovu, dokud uživatel nepsal (#40).
    let initial_type = pid_core::fleet::vehicle_info(&ride, state.fleet.get_untracked().as_deref())
        .map(|i| i.vehicle_type)
        .unwrap_or_default();
    let type_prefill = RwSignal::new(initial_type.clone());
    let vtype = RwSignal::new(initial_type);
    let type_touched = RwSignal::new(false);
    {
        let ride = ride.clone();
        Effect::new(move |_| {
            let fleet = state.fleet.get();
            if type_touched.get_untracked() {
                return;
            }
            let prefill = pid_core::fleet::vehicle_info(&ride, fleet.as_deref()).map(|i| i.vehicle_type).unwrap_or_default();
            type_prefill.set(prefill.clone());
            vtype.set(prefill);
        });
    }
    let note = RwSignal::new(ride.note.clone());
    let operator = RwSignal::new(ride.operator.clone());
    let equipment = equipment_text(&ride.equipment);
    let kind = RwSignal::new(ride.route_type);
    // Výběr v nabídce „Který vůz?“ (#48): (číslo, dopravce, typ, SPZ). Platí, jen dokud se číslo
    // a dopravce nezmění a uživatel typ ani SPZ nepřepíše ručně.
    let chosen = RwSignal::new(None::<(String, String, String, String)>);
    let choices = {
        let ride = ride.clone();
        Memo::new(move |_| {
            let fleet = state.fleet.get()?;
            // Druh jízdy jako po uložení (i podle linky změněné v téže úpravě).
            let ix = state.tt.get().index();
            let kind = route_type_on_save(&ride, line.get().trim(), ix.as_deref(), kind.get())
                .map(RouteKind::from_gtfs)
                .unwrap_or(RouteKind::Other);
            let (number, op) = (vehicle.get().trim().to_string(), operator.get().trim().to_string());
            // Označený vůz = vůz, který se uloží: výběr v nabídce; jinak ručně psaný typ (ne předvyplněný)
            // nebo typ a SPZ uložené u jízdy, pokud se číslo ani dopravce nezměnily; jinak předvolba.
            let same_vehicle = number == ride.vehicle.trim() && op == ride.operator.trim();
            let chosen_here = chosen.get().is_some_and(|(n, o, _, _)| n == number && o == op);
            let typed = vtype.get().trim() != type_prefill.get().trim();
            let t = match () {
                _ if chosen_here || typed => vtype.get(),
                _ if same_vehicle => ride.vehicle_type.clone(),
                _ => String::new(),
            };
            let p = if chosen_here || same_vehicle { plate.get() } else { String::new() };
            Some(fleet.choices(&op, &number, kind, &t, &p))
        })
    };
    let choices = Signal::derive(move || choices.get().unwrap_or_default());
    let board_time = RwSignal::new(to_input(&ride.board_time));
    let alight_time = RwSignal::new(ride.alight_time.as_ref().map(to_input).unwrap_or_default());
    let error = RwSignal::new(None::<String>);
    let confirm_delete = RwSignal::new(false);
    let board_sel = RwSignal::new(None::<u32>);
    let alight_sel = RwSignal::new(None::<u32>);
    let board_pos = ride.board_lat.zip(ride.board_lon);
    let alight_pos = ride.alight_lat.zip(ride.alight_lon);
    let board_near = Signal::derive(move || board_pos.or_else(|| state.last_pos()));
    let alight_near = Signal::derive(move || alight_pos.or(board_pos).or_else(|| state.last_pos()));
    let route_suggestions = move || {
        let q = line.get();
        state.tt.get().index().map(|ix| ix.search_routes(&q, 6)).unwrap_or_default()
    };

    let original = ride.clone();
    let save = move |_| {
        let mut r = original.clone();
        let Some(bt) = from_input(&board_time.get_untracked()) else {
            error.set(Some("Neplatný čas nástupu.".into()));
            return;
        };
        let at_text = alight_time.get_untracked();
        let at = if at_text.trim().is_empty() {
            None
        } else {
            match from_input(&at_text) {
                Some(t) => Some(t),
                None => {
                    error.set(Some("Neplatný čas výstupu.".into()));
                    return;
                }
            }
        };
        if at.is_some_and(|a| a <= bt) {
            error.set(Some("Výstup musí být po nástupu.".into()));
            return;
        }
        let ix = state.tt.get_untracked().index();
        let stop_id_for = |name: &str| -> String {
            ix.as_ref()
                .and_then(|ix| {
                    ix.search_groups(name, 5)
                        .into_iter()
                        .find(|g| g.name == name)
                        .map(|g| ix.tt.stops[ix.group_first_stop(g.group) as usize].gtfs_id.clone())
                })
                .unwrap_or_default()
        };
        let group_stop = |g: u32| {
            ix.as_ref().map(|ix| (ix.tt.stops[ix.group_first_stop(g) as usize].gtfs_id.clone(), ix.tt.group_name(g).to_string()))
        };
        // Vybraná zastávka z návrhů, jinak ruční text (stop_id jen při přesné shodě názvu).
        let bs = board_stop.get_untracked().trim().to_string();
        if let Some((id, name)) = board_sel.get_untracked().and_then(group_stop) {
            r.board_stop_id = id;
            r.board_stop_name = name;
        } else if bs != r.board_stop_name {
            r.board_stop_id = stop_id_for(&bs);
            r.board_stop_name = bs;
        }
        let als = alight_stop.get_untracked().trim().to_string();
        if let Some((id, name)) = alight_sel.get_untracked().and_then(group_stop) {
            r.alight_stop_id = Some(id);
            r.alight_stop_name = Some(name);
        } else if Some(&als) != r.alight_stop_name.as_ref() {
            r.alight_stop_id = (!als.is_empty()).then(|| stop_id_for(&als));
            r.alight_stop_name = (!als.is_empty()).then_some(als);
        }
        let ln = line.get_untracked().trim().to_string();
        r.route_type = route_type_on_save(&r, &ln, ix.as_deref(), kind.get_untracked());
        if ln != r.route_short_name {
            r.route_id = exact_route(ix.as_deref(), &ln).map(|(id, _)| id).unwrap_or_default();
            r.route_short_name = ln;
            r.trip_id = String::new();
            r.pattern_id = None;
            r.headsign = String::new();
        }
        r.board_time = bt;
        let new_vehicle = vehicle.get_untracked().trim().to_string();
        let new_plate = plate.get_untracked().trim().to_string();
        let new_operator = operator.get_untracked().trim().to_string();
        let vehicle_changed = new_vehicle != r.vehicle;
        let operator_changed = new_operator != r.operator;
        let plate_touched = new_plate != r.license_plate;
        r.license_plate = new_plate;
        // Dopravce dřív než vůz: podle něj se vůz hledá ve vozovém parku (#18).
        r.operator = new_operator;
        let fleet = state.fleet.get_untracked();
        // Jiný vůz → výbava, typ a SPZ podle nového vozu; ruční SPZ zůstane (#17, #18).
        if vehicle_changed {
            state.rides.with_untracked(|all| change_vehicle(&mut r, &new_vehicle, plate_touched, all, fleet.as_deref()));
        } else if operator_changed {
            state.rides.with_untracked(|all| fill_vehicle_details(&mut r, fleet.as_deref(), all, true));
        }
        apply_typed_type(&mut r, &type_prefill.get_untracked(), &vtype.get_untracked());
        // Vybraný vůz má přednost před doplněním podle předvoleného vozu, i s prázdnou SPZ (#48).
        if let Some((number, op, t, p)) = chosen.get_untracked()
            && number == r.vehicle.trim()
            && op == r.operator.trim()
        {
            r.vehicle_type = t;
            r.license_plate = p;
        }
        r.note = note.get_untracked().trim().to_string();
        r.alight_time = at;
        if at.is_some() {
            r.status = RideStatus::Done;
            if state.active_ride.get_untracked().as_deref() == Some(r.id.as_str()) {
                state.set_active_ride(None);
            }
        }
        r.updated_at = now_fixed();
        state.history_focus.set(Some(r.id.clone()));
        state.save_ride(r);
        state.show_toast("Uloženo");
        state.screen.set(Screen::History);
    };

    // Zpět na Historii, odscrollovanou na tuto jízdu (#49).
    let id_back = id.clone();
    let back = move |_| {
        state.history_focus.set(Some(id_back.clone()));
        state.screen.set(Screen::History);
    };

    let id_del = id.clone();
    let delete = move |_| {
        if !confirm_delete.get() {
            confirm_delete.set(true);
            return;
        }
        if let Some(mut r) = state.ride(&id_del) {
            r.deleted = true;
            r.updated_at = now_fixed();
            if state.active_ride.get_untracked().as_deref() == Some(r.id.as_str()) {
                state.set_active_ride(None);
            }
            state.save_ride(r);
            state.show_toast("Jízda smazána");
        }
        state.screen.set(Screen::History);
    };

    let in_progress = ride.status == RideStatus::InProgress;
    view! {
        <section class="edit">
            <h2>"Úprava jízdy"</h2>
            <datalist id="line-suggestions">
                <For each=route_suggestions key=|r| r.0.clone() let:r>
                    <option value=r.1.clone()>{RouteKind::from_gtfs(r.2).label_cs()}</option>
                </For>
            </datalist>
            <label>"Linka"
                <input type="text" list="line-suggestions" prop:value=move || line.get()
                    on:input=move |ev| line.set(event_target_value(&ev)) />
            </label>
            <Show when=move || route_suggestions().iter().all(|r| r.1 != line.get().trim())>
                <label>"Typ dopravy"
                    <select on:change=move |ev| kind.set(event_target_value(&ev).parse().ok())>
                        <option value="" selected=move || kind.get().is_none()>"—"</option>
                        {RouteKind::ALL.into_iter().filter_map(|k| k.to_gtfs().map(|t| (k, t))).map(|(k, t)| view! {
                            <option value=t.to_string() selected=move || kind.get() == Some(t)>{k.label_cs()}</option>
                        }).collect_view()}
                    </select>
                </label>
            </Show>
            <label>"Číslo vozu"
                <input type="text" inputmode="numeric" prop:value=move || vehicle.get()
                    on:input=move |ev| vehicle.set(event_target_value(&ev)) />
            </label>
            <Show when=move || !choices.get().is_empty()>
                <label>"Který vůz?"
                    // Hodnota přes vlastnost, ne atribut `selected`: volba, kterou uživatel vybral, atribut ignoruje.
                    // Bez předvolby (rovnocenné vozy) je vidět „— vyberte —“, ne první vůz (#48).
                    <select prop:value=move || choices.get().iter().position(|c| c.selected).map(|i| i.to_string()).unwrap_or_default()
                        on:change=move |ev| {
                        let Ok(i) = event_target_value(&ev).parse::<usize>() else { return };
                        let Some(c) = choices.get_untracked().get(i).cloned() else { return };
                        type_touched.set(true);
                        vtype.set(c.vehicle_type.clone());
                        plate.set(c.plate.clone());
                        chosen.set(Some((vehicle.get_untracked().trim().to_string(), operator.get_untracked().trim().to_string(), c.vehicle_type, c.plate)));
                    }>
                        <option value="" disabled=true>"— vyberte —"</option>
                        {move || choices.get().into_iter().enumerate().map(|(i, c)| view! {
                            <option value=i.to_string()>{c.label}</option>
                        }).collect_view()}
                    </select>
                </label>
            </Show>
            <label>"Typ vozu"
                <input type="text" placeholder="např. Škoda 15T" prop:value=move || vtype.get()
                    on:input=move |ev| {
                        type_touched.set(true);
                        chosen.set(None);
                        vtype.set(event_target_value(&ev));
                    } />
            </label>
            {equipment.map(|t| view! { <p class="muted small">"Výbava: " {t}</p> })}
            <VehicleTypeInfo ride=ride.clone() typed=vtype.into() />
            <label>"SPZ"
                <input type="text" autocapitalize="characters" placeholder="např. 1AB 2345" prop:value=move || plate.get()
                    on:input=move |ev| {
                        chosen.set(None);
                        plate.set(event_target_value(&ev));
                    } />
            </label>
            <label>"Dopravce"
                <input type="text" prop:value=move || operator.get()
                    on:input=move |ev| operator.set(event_target_value(&ev)) />
            </label>
            <label>"Nástup"</label>
            <StopInput text=board_stop selected=board_sel near=board_near placeholder="Nástupní zastávka" />
            <label>"Čas nástupu"
                <input type="datetime-local" prop:value=move || board_time.get()
                    on:input=move |ev| board_time.set(event_target_value(&ev)) />
            </label>
            <label>"Výstup"</label>
            <StopInput text=alight_stop selected=alight_sel near=alight_near placeholder="Výstupní zastávka" />
            <label>"Čas výstupu"
                <input type="datetime-local" prop:value=move || alight_time.get()
                    on:input=move |ev| alight_time.set(event_target_value(&ev)) />
            </label>
            <Show when=move || in_progress>
                <button class="secondary" on:click=move |_| alight_time.set(to_input(&now_fixed()))>"Ukončit teď"</button>
            </Show>
            <label>"Poznámka"
                <textarea rows="3" prop:value=move || note.get()
                    on:input=move |ev| note.set(event_target_value(&ev))></textarea>
            </label>
            {move || error.get().map(|e| view! { <p class="error">{e}</p> })}
            <div class="actions">
                <button class="primary big" on:click=save>"Uložit"</button>
                <button class="link" on:click=back>"Zpět"</button>
                <button class="link danger" on:click=delete>
                    {move || if confirm_delete.get() { "Opravdu smazat? Klepněte znovu" } else { "Smazat jízdu" }}
                </button>
            </div>
        </section>
    }
    .into_any()
}

#[component]
fn ReadOnly(ride: Ride) -> impl IntoView {
    let state = expect_context::<AppState>();
    let color = ride_color(&state, &ride);
    let id = ride.id.clone();
    let back = move |_| {
        state.history_focus.set(Some(id.clone()));
        state.screen.set(Screen::History);
    };
    let fmt = |t: &DateTime<FixedOffset>| local(t).format("%-d. %-m. %Y %H:%M").to_string();
    view! {
        <section class="edit">
            <h2>"Jízda – " {state.nickname(&ride.person)}</h2>
            <p><RouteBadge name=ride.route_short_name.clone() color=color /> " " {ride.headsign.clone()}</p>
            <p>"Nástup: " <strong>{ride.board_stop_name.clone()}</strong> ", " {fmt(&ride.board_time)}</p>
            <p>"Výstup: " <strong>{ride.alight_stop_name.clone().unwrap_or_else(|| "—".into())}</strong>
                {ride.alight_time.as_ref().map(|t| format!(", {}", fmt(t)))}</p>
            {ride.duration_minutes().filter(|m| *m >= 0).map(|m| view! { <p>"Doba: " {duration_label(m)}</p> })}
            {(!ride.vehicle.trim().is_empty()).then(|| view! { <p>"Vůz: " {ride.vehicle.trim().to_string()}</p> })}
            <VehicleTypeInfo ride=ride.clone() />
            {equipment_text(&ride.equipment).map(|t| view! { <p>"Výbava: " {t}</p> })}
            {(!ride.license_plate.is_empty()).then(|| view! { <p>"SPZ: " {ride.license_plate.clone()}</p> })}
            {(!ride.operator.is_empty()).then(|| view! { <p>"Dopravce: " {ride.operator.clone()}</p> })}
            {(!ride.note.trim().is_empty()).then(|| view! { <p class="note-text">"Poznámka: " {ride.note.clone()}</p> })}
            <p class="muted">"Jízdy jiných osob nelze upravovat."</p>
            <button class="link" on:click=back>"Zpět"</button>
        </section>
    }
}
