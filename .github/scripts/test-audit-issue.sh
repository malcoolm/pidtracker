#!/usr/bin/env bash
# Test skriptu audit-issue.sh nad uloženými výstupy cargo deny (#34). Bez sítě: DRY_RUN=1.
set -euo pipefail
cd "$(dirname "$0")"
out=$(DRY_RUN=1 ./audit-issue.sh fixtures/deny-advisory.json)
grep -q "založit issue" <<<"$out" || { echo "FAIL: chybí založení issue"; echo "$out"; exit 1; }
grep -q "RUSTSEC-2026-0650 serde_json" <<<"$out" || { echo "FAIL: chybí RUSTSEC-2026-0650"; echo "$out"; exit 1; }
[ "$(grep -c 'RUSTSEC-2026-0650' <<<"$out")" -eq 1 ] || { echo "FAIL: duplicita"; exit 1; }
out=$(DRY_RUN=1 ./audit-issue.sh fixtures/deny-clean.json)
grep -q "bez nálezů" <<<"$out" || { echo "FAIL: čistý audit"; echo "$out"; exit 1; }
out=$(DRY_RUN=1 EXISTING_BODY="- RUSTSEC-2026-0650 serde_json" ./audit-issue.sh fixtures/deny-advisory.json)
grep -q "doplnit issue" <<<"$out" && ! grep -q "RUSTSEC-2026-0650" <<<"$out" || { echo "FAIL: známé ID se má vynechat"; echo "$out"; exit 1; }
# Stažená (yanked) crate blokuje nasazení, audit ji musí nahlásit.
out=$(DRY_RUN=1 ./audit-issue.sh fixtures/deny-yanked.json)
grep -q "yanked serde 1.0.229" <<<"$out" || { echo "FAIL: chybí yanked serde"; echo "$out"; exit 1; }
# Selhání samotného cargo-deny nesmí vypadat jako čistý audit.
if out=$(DRY_RUN=1 ./audit-issue.sh fixtures/deny-error.json 2>&1); then echo "FAIL: chyba cargo-deny prošla"; echo "$out"; exit 1; fi
grep -q "cargo deny selhal" <<<"$out" || { echo "FAIL: chybí hláška o selhání"; echo "$out"; exit 1; }
if DRY_RUN=1 ./audit-issue.sh /dev/null >/dev/null 2>&1; then echo "FAIL: prázdný výstup bez souhrnu prošel"; exit 1; fi
# Zavřené issue (např. „přijato“ bez výjimky v deny.toml) se znovu otevře, nové se nezakládá.
out=$(DRY_RUN=1 CLOSED_NUMBER=7 ./audit-issue.sh fixtures/deny-advisory.json)
grep -q "znovu otevřít issue #7" <<<"$out" && grep -q "RUSTSEC-2026-0650" <<<"$out" || { echo "FAIL: zavřené issue se má znovu otevřít se všemi hlášeními"; echo "$out"; exit 1; }
echo "audit-issue: ok"
