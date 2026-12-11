//! Parser stránky přehledu vozů dopravce na seznam-autobusu.cz
//! (`/seznam?prov=1&iddopravce=…&page=…`).

use scraper::{ElementRef, Html, Selector};

/// Vůz z přehledu vozů dopravce.
#[derive(Clone, Debug, PartialEq)]
pub struct ScrapedVehicle {
    pub car_id: String,
    /// Aktuální evidenční číslo bez římské přípony (feed ji neposílá); pomlčky a písmena zůstávají.
    pub number: String,
    pub vehicle_type: String,
    pub year: Option<u16>,
    pub plate: String,
    /// Aktuální dopravce vozu podle webu.
    pub current_operator: String,
    /// Kód stavu vozu z třídy řádku `original-state-<kód>` (`zar` = provozní, `muz` = historický, …).
    pub state: String,
}

#[derive(Debug)]
pub struct FleetPage {
    /// Název dopravce z nadpisu „{název}: vozový park“.
    pub heading_operator: String,
    pub vehicles: Vec<ScrapedVehicle>,
    pub has_next: bool,
}

/// Stránka je opravdu přehled vozů (nadpis „…: vozový park“), ne chybová nebo jiná stránka.
pub fn is_fleet_page(page: &FleetPage) -> bool {
    !page.heading_operator.is_empty()
}

/// Ochranná stránka hostingu (Websupport), na kterou se jen čeká, než ji prohlížeč dokončí.
pub fn is_challenge(html: &str) -> bool {
    html.contains("Protected by Websupport") || html.contains("Checking your browser")
}

fn sel(s: &str) -> Selector {
    Selector::parse(s).expect("platný CSS selektor")
}

fn text(el: ElementRef) -> String {
    el.text().collect::<Vec<_>>().join(" ").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn first_text(row: ElementRef, s: &Selector) -> Option<String> {
    row.select(s).next().map(text).filter(|t| !t.is_empty())
}

/// Bez římské přípony oddělené mezerou („3031 III“ → „3031“).
fn strip_roman(s: &str) -> String {
    let s = s.trim();
    match s.rsplit_once(' ') {
        Some((head, tail)) if !tail.is_empty() && tail.chars().all(|c| matches!(c, 'I' | 'V' | 'X')) => head.trim().to_string(),
        _ => s.to_string(),
    }
}

/// Číslo bez římské přípony; zástupný text bez písmen a číslic („?“ = neznámé) = žádné číslo.
fn clean_number(s: &str) -> String {
    let n = strip_roman(s);
    if n.chars().any(char::is_alphanumeric) { n } else { String::new() }
}

/// Evidenční číslo: vlastní text prvku bez `<sup>` (římská přípona „1939<sup>VIII</sup>“).
fn vehicle_number(el: ElementRef) -> String {
    let own: String = el
        .children()
        .filter_map(|n| n.value().as_text().map(|t| t.to_string()))
        .collect();
    clean_number(&own)
}

pub fn parse_page(html: &str, page: u32) -> FleetPage {
    let doc = Html::parse_document(html);
    let heading_operator = doc
        .select(&sel("h1"))
        .next()
        .map(text)
        .and_then(|h| h.strip_suffix(": vozový park").map(|n| n.trim().to_string()))
        .unwrap_or_default();

    let (s_type, s_year, s_plate, s_num_bold, s_num, s_op) = (
        sel("td.manufacturer-type"),
        sel("td.font085"),
        sel("td.plates span.value-wrap"),
        sel("td.numbers span.number.bold"),
        sel("td.numbers span.number"),
        sel("td.current-operator > b"),
    );
    // Vůz = několik řádků tr.car-line se stejným data-car-id (v pořadí stránky).
    let mut order: Vec<String> = Vec::new();
    let mut acc: std::collections::HashMap<String, ScrapedVehicle> = std::collections::HashMap::new();
    for row in doc.select(&sel("tr.car-line[data-car-id]")) {
        let id = row.value().attr("data-car-id").unwrap_or_default().to_string();
        let v = acc.entry(id.clone()).or_insert_with(|| {
            order.push(id.clone());
            ScrapedVehicle {
                car_id: id.clone(),
                number: String::new(),
                vehicle_type: String::new(),
                year: None,
                plate: String::new(),
                current_operator: String::new(),
                state: String::new(),
            }
        });
        if v.state.is_empty()
            && let Some(code) = row
                .value()
                .attr("class")
                .and_then(|c| c.split_whitespace().find_map(|t| t.strip_prefix("original-state-")))
        {
            v.state = code.to_string();
        }
        if let Some(t) = first_text(row, &s_type) {
            v.vehicle_type = t;
        }
        if let Some(y) = first_text(row, &s_year) {
            v.year = y.trim().parse().ok();
        }
        if let Some(p) = first_text(row, &s_plate) {
            v.plate = p;
        }
        if let Some(n) = row.select(&s_num_bold).next().or_else(|| row.select(&s_num).next()) {
            v.number = vehicle_number(n);
        }
        if let Some(o) = first_text(row, &s_op) {
            v.current_operator = o;
        }
    }
    let vehicles = order.into_iter().filter_map(|id| acc.remove(&id)).filter(|v| !v.number.is_empty()).collect();

    let next = format!("page={}", page + 1);
    let has_next = doc.select(&sel("a[href]")).any(|a| {
        a.value().attr("href").is_some_and(|h| {
            h.split_once("/seznam?").is_some_and(|(_, q)| q.split('&').any(|kv| kv == next))
        })
    });

    FleetPage { heading_operator, vehicles, has_next }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KOKORIN: &str = include_str!("../../tests/fixtures/vozovy-park/kokorinsky-sok-1102-p1.html");
    const ABOUT_ME: &str = include_str!("../../tests/fixtures/vozovy-park/about-me-209-p1.html");
    const DPP: &str = include_str!("../../tests/fixtures/vozovy-park/dpp-106-p1.html");
    const ARRIVA: &str = include_str!("../../tests/fixtures/vozovy-park/arriva-253-p4.html");

    #[test]
    fn parses_small_operator() {
        let p = parse_page(KOKORIN, 1);
        assert_eq!(p.heading_operator, "Kokořínský SOK");
        assert!(!p.has_next);
        // 10 vozů, jeden bez evidenčního čísla se vynechá.
        assert_eq!(p.vehicles.len(), 9);
        assert_eq!(
            p.vehicles[0],
            ScrapedVehicle {
                car_id: "58451".into(),
                number: "1357".into(),
                vehicle_type: "KHMC Mercedes-Benz Sprinter 519 BlueTEC".into(),
                year: Some(2016),
                plate: "3SC 3505".into(),
                current_operator: "Kokořínský SOK".into(),
                state: "zar".into(),
            }
        );
        let v = p.vehicles.iter().find(|v| v.number == "1361").unwrap();
        assert_eq!((v.vehicle_type.as_str(), v.year, v.plate.as_str()), ("Dekstra LE 37 L CNG", Some(2022), "5SM 3234"));
    }

    #[test]
    fn takes_bold_number_and_strips_roman_suffix() {
        let p = parse_page(ABOUT_ME, 1);
        assert_eq!(p.vehicles.len(), 44);
        assert!(p.vehicles.iter().any(|v| v.number == "1939" && v.plate == "3SB 9906"));
        // Buňka „9992 / 1915III“: aktuální je zvýrazněné 1915.
        assert!(p.vehicles.iter().any(|v| v.number == "1915"));
        assert!(!p.vehicles.iter().any(|v| v.number == "9992"));
    }

    #[test]
    fn detects_next_page() {
        let p = parse_page(DPP, 1);
        assert!(p.has_next);
        assert_eq!(p.vehicles.len(), 100);
        assert!(p.vehicles.iter().any(|v| v.number == "88"));
    }

    #[test]
    fn next_page_link_with_page_last_in_query() {
        let html = |href: &str| format!("<html><h1>X: vozový park</h1><a href=\"{href}\">2</a></html>");
        assert!(parse_page(&html("/seznam?iddopravce=1&amp;prov=1&amp;page=2"), 1).has_next);
        assert!(!parse_page(&html("/seznam?iddopravce=1&amp;page=21"), 1).has_next);
    }

    #[test]
    fn junk_page_is_not_valid() {
        assert!(!is_fleet_page(&parse_page("<html><body>Nelze otevřít stránku</body></html>", 1)));
        assert!(is_fleet_page(&parse_page(KOKORIN, 1)));
    }

    #[test]
    fn detects_challenge() {
        assert!(is_challenge(
            "<html><title>Kontrolujeme váš prehliadač…</title>Checking your browser… Protected by Websupport</html>"
        ));
        assert!(!is_challenge(KOKORIN));
    }

    #[test]
    fn keeps_full_number_with_hyphen() {
        let p = parse_page(ARRIVA, 4);
        assert!(p.vehicles.iter().any(|v| v.number == "71-1101" && v.plate == "2TE 1601"));
        assert!(!p.vehicles.iter().any(|v| v.number == "71"));
    }

    #[test]
    fn reads_vehicle_state() {
        let p = parse_page(DPP, 1);
        assert_eq!(p.vehicles.iter().find(|v| v.number == "109").unwrap().state, "muz");
        assert!(p.vehicles.iter().filter(|v| v.state == "zar").count() > 0);
    }

    #[test]
    fn strips_roman_suffix_after_space() {
        assert_eq!(strip_roman("3031 III"), "3031");
        assert_eq!(strip_roman("71-1101"), "71-1101");
        assert_eq!(strip_roman("12E"), "12E");
    }

    #[test]
    fn placeholder_number_is_no_number() {
        assert_eq!(clean_number(" ? "), "");
        assert_eq!(clean_number("E30"), "E30");
        assert_eq!(clean_number("3031 III"), "3031");
    }
}
