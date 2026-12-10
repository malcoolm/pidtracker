pub mod parse;
pub mod data;

use std::path::Path;

use anyhow::{Context, Result};

/// Data vozového parku v repu (relativně ke kořeni).
pub const FLEET_CSV: &str = "data/vozovy-park.csv";
pub const FLEET_META: &str = "data/vozovy-park.meta.json";
pub const OPERATORS_CSV: &str = "data/vozovy-park-dopravci.csv";
/// Soubor pro aplikaci (relativně k `dist/`).
pub const DIST_FILE: &str = "data/vozovy-park.json";

/// Pro `cargo xtask dist`: z CSV v repu zapíše `dist/data/vozovy-park.json`; chybí-li data, přeskočí.
pub fn bundle(root: &Path, dist: &Path) -> Result<()> {
    let (csv, meta, ops) = (root.join(FLEET_CSV), root.join(FLEET_META), root.join(OPERATORS_CSV));
    if !(csv.exists() && meta.exists() && ops.exists()) {
        println!("vozový park: chybí, přeskočeno");
        return Ok(());
    }
    let rows = data::read_csv(&std::fs::read_to_string(&csv)?)?;
    let operators = data::read_operators(&std::fs::read_to_string(&ops)?)?;
    let meta: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&meta)?)?;
    let downloaded = meta["stazeno"].as_str().context("vozovy-park.meta.json: chybí \"stazeno\"")?;
    let file = data::to_fleet_file(&rows, &operators, downloaded);
    let json = serde_json::to_string(&file)?;
    let out = dist.join(DIST_FILE);
    std::fs::create_dir_all(out.parent().expect("soubor má složku"))?;
    std::fs::write(&out, &json)?;
    println!("vozový park ({downloaded}): {} vozů, {:.0} kB", file.vehicles.len(), json.len() as f64 / 1024.0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundle_writes_json_and_skips_missing() {
        let root = std::env::temp_dir().join(format!("pidt-fleet-{}", std::process::id()));
        let dist = root.join("dist");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("data")).unwrap();
        bundle(&root, &dist).unwrap();
        assert!(!dist.join(DIST_FILE).exists());

        std::fs::write(root.join(OPERATORS_CSV), "gtfs_nazev,iddopravce\n\"Dopravní podnik hl. m. Prahy, akciová společnost\",106\n").unwrap();
        std::fs::write(root.join(FLEET_CSV), "dopravce,cislo,typ,rok,spz\n\"Dopravní podnik hl. m. Prahy, akciová společnost\",9301,Škoda 15T3,2014,\n").unwrap();
        std::fs::write(root.join(FLEET_META), r#"{"stazeno": "2026-12-10"}"#).unwrap();
        bundle(&root, &dist).unwrap();
        let f: pid_core::fleet::FleetFile =
            serde_json::from_str(&std::fs::read_to_string(dist.join(DIST_FILE)).unwrap()).unwrap();
        assert_eq!(f.downloaded, "2026-12-10");
        assert_eq!(f.vehicles[0].number, "9301");
        assert_eq!(f.vehicles[0].year, Some(2014));
        let _ = std::fs::remove_dir_all(&root);
    }
}
