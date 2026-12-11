//! Drobné pomůcky: čas, localStorage, formátování.

use chrono::{DateTime, FixedOffset};
use chrono_tz::Tz;
use pid_core::time::{TZ, now_prague};
use serde::Serialize;
use serde::de::DeserializeOwned;

pub fn now() -> DateTime<Tz> {
    now_prague(js_sys::Date::now())
}

pub fn now_fixed() -> DateTime<FixedOffset> {
    now().fixed_offset()
}

pub fn local(t: &DateTime<FixedOffset>) -> DateTime<Tz> {
    t.with_timezone(&TZ)
}

pub fn hhmm(t: &DateTime<FixedOffset>) -> String {
    local(t).format("%H:%M").to_string()
}

/// „25 min“, „1 h 05 min“
pub fn duration_label(minutes: i64) -> String {
    if minutes < 60 {
        format!("{minutes} min")
    } else {
        format!("{} h {:02} min", minutes / 60, minutes % 60)
    }
}

/// Měřicí značka pro `cargo xtask perf` (#51); bez `performance` nic nedělá.
pub fn perf_mark(name: &str) {
    if let Some(p) = web_sys::window().and_then(|w| w.performance()) {
        let _ = p.mark(name);
    }
}

/// Měření od značky `start_mark` do teď (#51); chyby se tiše ignorují. Drží jen poslední
/// měření daného jména a značku po něm smaže, aby se záznamy na telefonu nehromadily
/// (tabule odjezdů se přepočítává každých 30 s).
pub fn perf_measure(name: &str, start_mark: &str) {
    if let Some(p) = web_sys::window().and_then(|w| w.performance()) {
        p.clear_measures_with_measure_name(name);
        let _ = p.measure_with_start_mark(name, start_mark);
        p.clear_marks_with_mark_name(start_mark);
    }
}

/// Posun okna na začátek stránky.
pub fn scroll_to_top() {
    if let Some(w) = web_sys::window() {
        w.scroll_to_with_x_and_y(0.0, 0.0);
    }
}

/// Odscrolluje prvek s daným `id` doprostřed okna; `false`, když na stránce není.
pub fn scroll_into_view_center(id: &str) -> bool {
    let Some(el) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id(id)) else {
        return false;
    };
    let opts = web_sys::ScrollIntoViewOptions::new();
    opts.set_block(web_sys::ScrollLogicalPosition::Center);
    el.scroll_into_view_with_scroll_into_view_options(&opts);
    true
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

pub fn ls_get_str(key: &str) -> Option<String> {
    storage()?.get_item(key).ok()?
}

pub fn ls_set_str(key: &str, value: &str) {
    if let Some(s) = storage() {
        let _ = s.set_item(key, value);
    }
}

pub fn ls_remove(key: &str) {
    if let Some(s) = storage() {
        let _ = s.remove_item(key);
    }
}

pub fn ls_get<T: DeserializeOwned>(key: &str) -> Option<T> {
    serde_json::from_str(&ls_get_str(key)?).ok()
}

pub fn ls_set<T: Serialize>(key: &str, value: &T) {
    if let Ok(s) = serde_json::to_string(value) {
        ls_set_str(key, &s);
    }
}

/// Klíče v localStorage.
pub mod keys {
    pub const TOKEN: &str = "pt.token";
    pub const ME: &str = "pt.me";
    pub const NICKNAMES: &str = "pt.nicknames";
    pub const ACTIVE_RIDE: &str = "pt.active_ride_id";
    pub const LAST_SEEN_BUILD: &str = "pt.last_seen_build";
    pub const LAST_SYNC: &str = "pt.last_sync";
    pub const LAST_FIX: &str = "pt.last_fix";
    pub const ALERTS: &str = "pt.alerts";
    pub const ALERTS_SEEN: &str = "pt.alerts_seen";
    pub const PLANNER_BUFFER_MIN: &str = "pt.planner_buffer_min";
    pub const PLANNER_EXCLUDED: &str = "pt.planner_excluded";
    /// Sezónní vzhled zapnutý (#25); jen v zařízení, výchozí `true`.
    pub const SEASONAL_LOOK: &str = "pt.seasonal_look";
}

/// Je aplikace na pozadí (zamčený telefon, jiná aplikace)?
pub fn page_hidden() -> bool {
    web_sys::window().and_then(|w| w.document()).is_some_and(|d| d.hidden())
}

pub fn reload() {
    if let Some(w) = web_sys::window() {
        let _ = w.location().reload();
    }
}

/// Barva linky jako CSS hex.
pub fn css_color(color: u32) -> String {
    format!("#{color:06x}")
}

/// Standardní barvy PID podle typu dopravy (pro jízdy bez barvy z jízdního řádu).
pub fn kind_color(route_type: Option<u16>) -> u32 {
    match route_type {
        Some(0) => 0x7a0603,
        Some(1) => 0x00a562,
        Some(2) => 0x0a4a8f,
        Some(4) => 0x00b2e3,
        Some(7) => 0xc5aa00,
        Some(11) => 0x80166f,
        _ => 0x007da8,
    }
}
