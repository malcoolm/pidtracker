#!/usr/bin/env bash
# Denní audit (#34): z JSON výstupu `cargo deny --format json check advisories` založí nebo doplní
# jedno otevřené issue „k probrání“. Duplicitní issue ani opakovaná ID nezakládá.
#   DRY_RUN=1        jen vypíše, co by udělal (pro test)
#   EXISTING_BODY=…  v DRY_RUN text existujícího issue (simulace)
set -euo pipefail
TITLE="Zranitelnosti v závislostech (denní audit)"
file=${1:?použití: audit-issue.sh <deny.json>}

# Selhání samotného cargo-deny (chyba v logu, chybí souhrn) nesmí vypadat jako čistý audit.
if jq -e 'select(.type == "log" and .fields.level == "ERROR")' "$file" >/dev/null \
  || ! jq -e 'select(.type == "summary")' "$file" >/dev/null; then
  echo "cargo deny selhal, výsledek auditu není k dispozici:" >&2
  jq -r 'select(.type == "log") | .fields.message' "$file" >&2 || cat "$file" >&2
  exit 1
fi

# Řádky „RUSTSEC-… crate“ pro chyby s ID hlášení (vulnerability, unsound, unmaintained)
# a „yanked crate verze“ pro stažené verze – obojí zastaví nasazení (#32).
found=$(jq -r 'select(.type == "diagnostic") | .fields | select(.severity == "error")
  | if .advisory != null then "\(.advisory.id) \(.graphs[0].Krate.name // "?")"
    elif .code == "yanked" then "yanked \(.graphs[0].Krate.name // "?") \(.graphs[0].Krate.version // "?")"
    else empty end' "$file" | sort -u)

if [ -z "$found" ]; then
  echo "bez nálezů"
  exit 0
fi

if [ "${DRY_RUN:-}" = 1 ]; then
  number=$([ -n "${EXISTING_BODY:-}" ] && echo 1 || true)
  existing=${EXISTING_BODY:-}
else
  number=$(gh issue list --state open --search "\"$TITLE\" in:title" --json number,title \
    -q ".[] | select(.title == \"$TITLE\") | .number" | head -1)
  existing=""
  if [ -n "$number" ]; then
    existing=$(gh issue view "$number" --json body,comments -q '.body, .comments[].body')
  fi
fi

new=""
while read -r line; do
  grep -qF -- "$line" <<<"$existing" || new+="- $line"$'\n'
done <<<"$found"

if [ -z "$new" ]; then
  echo "nic nového (issue #$number už všechna hlášení obsahuje)"
  exit 0
fi

run=${GITHUB_SERVER_URL:-https://github.com}/${GITHUB_REPOSITORY:-}/actions/runs/${GITHUB_RUN_ID:-}
if [ -z "$number" ]; then
  body="Denní \`cargo deny check advisories\` našel hlášení RustSec nebo stažené (yanked) verze:"$'\n\n'"$new"$'\n'"Běh: $run"$'\n\n'"Vyřešit opravou závislosti, nebo vědomou výjimkou v \`deny.toml\` s komentářem; jinak zastaví pondělní nasazení (#32)."
  if [ "${DRY_RUN:-}" = 1 ]; then echo "založit issue: $TITLE"; echo "$new"; exit 0; fi
  gh issue create --title "$TITLE" --label chyba --label "k probrání" --body "$body"
else
  body="Nová hlášení z denního auditu:"$'\n\n'"$new"$'\n'"Běh: $run"
  if [ "${DRY_RUN:-}" = 1 ]; then echo "doplnit issue #$number"; echo "$new"; exit 0; fi
  gh issue comment "$number" --body "$body"
fi
