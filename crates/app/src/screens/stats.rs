//! Statistiky: období (týden/měsíc/rok/celkem), osoby, počty, čas, typy dopravy, linky.

use leptos::prelude::*;
use std::collections::HashMap;

use pid_core::fleet::with_fleet_types;
use pid_core::stats::{Period, PeriodKind, PersonStats, StatsQuery, compute, compute_combined, km_label, rides_word};

use crate::state::AppState;
use crate::util::{css_color, duration_label, kind_color, now};
use crate::season::{Vignette, XmasVignette};

#[derive(Clone, PartialEq)]
enum Who {
    Me,
    Other(String),
    Both,
}

#[component]
pub fn Stats() -> impl IntoView {
    let state = expect_context::<AppState>();
    let period = RwSignal::new(Period::containing(PeriodKind::Month, now().date_naive()));
    let who = RwSignal::new(Who::Both);

    let me = move || state.me.get().unwrap_or_default().to_lowercase();
    let others = move || {
        let me = me();
        let mut p: Vec<String> = state.rides.with(|rs| {
            rs.iter().map(|r| r.person.to_lowercase()).filter(|p| *p != me).collect()
        });
        p.sort();
        p.dedup();
        p
    };
    // Vzdálenosti jízd (#20) jednou pro všechny jízdy; přepnutí období je pak nepřepočítává.
    let distances = Memo::new(move |_| {
        let Some(ix) = state.tt.get().index() else { return HashMap::new() };
        state.rides.with(|rs| {
            rs.iter()
                .filter_map(|r| {
                    let alight = r.alight_stop_id.as_deref()?;
                    Some((r.id.clone(), ix.ride_distance_m(&r.route_id, &r.board_stop_id, alight)?))
                })
                .collect::<HashMap<String, f64>>()
        })
    });
    let result = Memo::new(move |_| {
        let persons = match who.get() {
            Who::Me => vec![me()],
            Who::Other(p) => vec![p],
            Who::Both => {
                let mut v = vec![me()];
                v.extend(others());
                v
            }
        };
        let q = StatsQuery { period: period.get(), persons };
        // „Oba“ = jeden souhrnný blok, ostatní volby jedna osoba; příznak jde i do klíče <For>.
        distances.with(|dist| {
            let km = |r: &pid_core::ride::Ride| dist.get(&r.id).copied();
            // Typ vozu z vozového parku tam, kde u jízdy chybí (#18).
            let fleet = state.fleet.get();
            let rides = state.rides.with(|rs| with_fleet_types(rs, fleet.as_deref()));
            if who.get() == Who::Both {
                vec![(true, compute_combined(&rides, &q, &km))]
            } else {
                compute(&rides, &q, &km).into_iter().map(|p| (false, p)).collect::<Vec<_>>()
            }
        })
    });
    let set_kind = move |k: PeriodKind| period.set(Period::containing(k, now().date_naive()));

    view! {
        <section class="stats">
            <XmasVignette kind=Vignette::Tree />
            <h2>"Statistiky"</h2>
            <div class="segmented">
                {[(PeriodKind::Week, "Týden"), (PeriodKind::Month, "Měsíc"), (PeriodKind::Year, "Rok"), (PeriodKind::All, "Celkem")]
                    .into_iter()
                    .map(|(k, label)| view! {
                        <button class:selected=move || period.get().kind() == k on:click=move |_| set_kind(k)>{label}</button>
                    })
                    .collect_view()}
            </div>
            <Show when=move || period.get() != Period::All>
                <div class="period-nav">
                    <button class="icon" on:click=move |_| period.update(|p| *p = p.prev())>"‹"</button>
                    <span>{move || period.get().label_cs()}</span>
                    <button class="icon" on:click=move |_| period.update(|p| *p = p.next())>"›"</button>
                </div>
            </Show>
            <div class="segmented">
                <button class:selected=move || who.get() == Who::Me on:click=move |_| who.set(Who::Me)>"Já"</button>
                <For each=others key=|p| p.clone() let:p>
                    {
                        let p2 = p.clone();
                        let label = state.nickname(&p);
                        view! {
                            <button class:selected=move || who.get() == Who::Other(p.clone())
                                on:click=move |_| who.set(Who::Other(p2.clone()))>{label}</button>
                        }
                    }
                </For>
                <button class:selected=move || who.get() == Who::Both on:click=move |_| who.set(Who::Both)>"Oba"</button>
            </div>
            <div class="stats-grid">
                <For each=move || result.get() key=|(both, p)| (*both, p.person.clone(), p.rides, p.minutes, p.distance_m.round() as u64, p.series.len()) let:item>
                    {let (both, ps) = item;
                    if both {
                        view! { <PersonCard stats=ps title="Oba".to_string() /> }.into_any()
                    } else {
                        view! { <PersonCard stats=ps /> }.into_any()
                    }}
                </For>
            </div>
        </section>
    }
}

#[component]
fn PersonCard(stats: PersonStats, #[prop(optional)] title: Option<String>) -> impl IntoView {
    let state = expect_context::<AppState>();
    let is_me = state.me.get_untracked().is_some_and(|m| m.eq_ignore_ascii_case(&stats.person));
    let name = title.unwrap_or_else(|| if is_me { "Já".to_string() } else { state.nickname(&stats.person) });
    let max_kind = stats.by_kind.iter().map(|k| k.1).max().unwrap_or(1).max(1);
    view! {
        <article class="card">
            <h3>{name}</h3>
            <div class="kpis">
                <div><strong>{stats.rides}</strong><span>{rides_word(stats.rides)}</span></div>
                <div><strong>{duration_label(stats.minutes)}</strong><span>"v MHD"</span></div>
                <div><strong>{km_label(stats.distance_m)}</strong><span>"ujeto"</span></div>
            </div>
            <Show when=move || stats.rides == 0>
                <p class="muted">"V tomto období žádné jízdy."</p>
            </Show>
            <div class="bars">
                {stats.by_kind.iter().map(|(kind, n)| {
                    let w = *n as f64 / max_kind as f64 * 100.0;
                    let color = css_color(kind_color(kind.to_gtfs()));
                    view! {
                        <div class="bar-row">
                            <span class="bar-label">{kind.label_cs()}</span>
                            <span class="bar"><span style=format!("width:{w:.0}%;background:{color}")></span></span>
                            <span class="bar-value">{*n}</span>
                        </div>
                    }
                }).collect_view()}
            </div>
            <Show when={let empty = stats.top_routes.is_empty(); move || !empty}>
                <h4>"Nejčastější linky"</h4>
                <ol class="top">
                    {stats.top_routes.iter().map(|(r, n)| view! { <li><strong>{r.clone()}</strong> {format!(" × {n}")}</li> }).collect_view()}
                </ol>
            </Show>
            <CountList title="Dopravci" items=stats.by_operator.clone() />
            <CountList title="Typy vozů" items=stats.by_vehicle_type.clone() />
            <CountList
                title="Nejčastější vozy"
                items=stats
                    .by_vehicle
                    .iter()
                    .map(|v| {
                        let label = std::iter::once(v.vehicle.clone())
                            .chain(v.plate.clone())
                            .chain(v.vehicle_type.clone())
                            .collect::<Vec<_>>()
                            .join(" · ");
                        (label, v.rides)
                    })
                    .collect()
            />
            <SeriesChart series=stats.series.clone() />
        </article>
    }
}

/// Seznam „název × počet“ (dopravci, vozy); prázdný seznam se nezobrazí.
#[component]
fn CountList(title: &'static str, items: Vec<(String, u32)>) -> impl IntoView {
    if items.is_empty() {
        return ().into_any();
    }
    view! {
        <h4>{title}</h4>
        <ul class="counts">
            {items.into_iter().map(|(name, n)| view! {
                <li><span class="count-name">{name}</span><span class="count-value">{n}</span></li>
            }).collect_view()}
        </ul>
    }
    .into_any()
}

/// Jednoduchý sloupcový graf v SVG.
#[component]
fn SeriesChart(series: Vec<(String, u32)>) -> impl IntoView {
    let max = series.iter().map(|s| s.1).max().unwrap_or(0);
    if series.is_empty() || max == 0 {
        return ().into_any();
    }
    let n = series.len() as f64;
    let (w, h, label_h) = (300.0, 90.0, 14.0);
    let slot = w / n;
    let bar_w = (slot * 0.7).max(1.0);
    let every = (series.len() / 8).max(1);
    view! {
        <svg class="chart" viewBox=format!("0 0 {w} {}", h + label_h) role="img" aria-label="Počet jízd v čase">
            {series.iter().enumerate().map(|(i, (label, v))| {
                let bh = (*v as f64 / max as f64) * (h - 12.0);
                let x = i as f64 * slot + (slot - bar_w) / 2.0;
                let show_label = i % every == 0;
                view! {
                    <g>
                        <rect x=x y=h - bh width=bar_w height=bh rx="1.5" class="chart-bar"><title>{format!("{label}: {v}")}</title></rect>
                        {(*v > 0 && n <= 12.0).then(|| view! { <text x=x + bar_w / 2.0 y=h - bh - 2.0 class="chart-value" text-anchor="middle">{*v}</text> })}
                        {show_label.then(|| view! { <text x=x + bar_w / 2.0 y=h + label_h - 2.0 class="chart-label" text-anchor="middle">{label.clone()}</text> })}
                    </g>
                }
            }).collect_view()}
        </svg>
    }
    .into_any()
}
