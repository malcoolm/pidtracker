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
echo "audit-issue: ok"
