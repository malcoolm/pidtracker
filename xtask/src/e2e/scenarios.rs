//! Scénáře testů v prohlížeči; každý odkazuje na kontrolní bod (`docs/testing-iphone.md`) nebo issue.

use anyhow::Result;

use super::{Ctx, Outcome, Scenario, seed};

/// Všechny scénáře v pořadí spuštění.
pub fn all() -> Vec<(&'static str, Scenario)> {
    vec![("historie_nacte_jizdy", historie_nacte_jizdy)]
}

/// Připravené jízdy se v Historii ukážou všechny (základ ostatních scénářů).
fn historie_nacte_jizdy(ctx: &Ctx) -> Result<Outcome> {
    ctx.open_history(&seed::history_rides(ctx.now))?;
    Ok(Outcome::Pass)
}
