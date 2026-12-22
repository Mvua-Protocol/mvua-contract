#!/usr/bin/env bash
#
# renew-ttl.sh - price, and optionally pay, the rent that keeps the deployed
# contracts live (DR-0046). Extends the instance and code of all five contracts,
# the oracle's registered publishers, and the index definitions.
#
# Extending a TTL is permissionless and changes no contract state. The price is
# set by the whole network and can jump, so this prints prices by default and
# refuses to send above MAX_XLM in total.
#
# Usage:
#   ./renew-ttl.sh                  # prices only, sends nothing
#   MAX_XLM=5 ./renew-ttl.sh --send
#
# Optional: DAYS (default 120), PUBLISHERS (space separated hex public keys),
# INDEX_IDS (default "1 2 3 4"), NETWORK, MVUA_SOURCE.

set -euo pipefail
cd "$(dirname "$0")"
# shellcheck disable=SC1091
source ./addresses.env

NETWORK="${NETWORK:-testnet}"
SOURCE="${MVUA_SOURCE:-deployer}"
DAYS="${DAYS:-120}"
MAX_XLM="${MAX_XLM:-5}"
INDEX_IDS="${INDEX_IDS:-1 2 3 4}"
PUBLISHERS="${PUBLISHERS:-}"
LEDGERS=$((DAYS * 17280))
SEND=false
[[ "${1:-}" == "--send" ]] && SEND=true
[[ "$MAX_XLM" =~ ^[0-9]+$ ]] || { echo "MAX_XLM must be a whole number" >&2; exit 1; }
MAX_STROOPS=$((MAX_XLM * 10000000))

extend() { # args: the target flags for `stellar contract extend`
  stellar contract extend "$@" --durability persistent --ledgers-to-extend "$LEDGERS" \
    --source "$SOURCE" --network "$NETWORK"
}

# Resource fee in stroops, from a simulation. Fails if it cannot be read, so an
# unknown price is never treated as free.
price() {
  local fee
  fee=$(extend "$@" --build-only 2>/dev/null |
    stellar tx simulate --source "$SOURCE" --network "$NETWORK" 2>/dev/null |
    stellar tx decode | grep -oE '"resource_fee": ?"?[0-9]+' | grep -oE '[0-9]+$')
  [[ -n "$fee" ]] || return 1
  echo "$fee"
}

key() { echo "$1" | stellar xdr encode --type ScVal; }
xlm() { awk -v s="$1" 'BEGIN { printf "%.4f", s / 10000000 }'; }

NAMES=()
TARGETS=()
add() { NAMES+=("$1"); TARGETS+=("$2"); }

for pair in "risk-pool:$RISK_POOL_ID" "policy:$POLICY_ID" "oracle-adapter:$ORACLE_ID" \
  "trigger-engine:$TRIGGER_ID" "payout-vault:$VAULT_ID"; do
  name="${pair%%:*}" id="${pair##*:}"
  add "$name instance" "--id $id"
  add "$name code" "--wasm-hash $(stellar contract info hash --id "$id" --network "$NETWORK" 2>/dev/null)"
done
for pk in $PUBLISHERS; do
  add "publisher ${pk:0:8}" "--id $ORACLE_ID --key-xdr $(key "{\"vec\":[{\"symbol\":\"Publisher\"},{\"bytes\":\"$pk\"}]}")"
done
for i in $INDEX_IDS; do
  add "index $i" "--id $TRIGGER_ID --key-xdr $(key "{\"vec\":[{\"symbol\":\"IndexDef\"},{\"u64\":\"$i\"}]}")"
done

total=0
echo "Rent to extend to $DAYS days on $NETWORK:"
for n in "${!NAMES[@]}"; do
  # shellcheck disable=SC2086
  fee=$(price ${TARGETS[$n]}) || { echo "could not price ${NAMES[$n]}; nothing sent" >&2; exit 1; }
  total=$((total + fee))
  printf '  %-26s %16s XLM\n' "${NAMES[$n]}" "$(xlm "$fee")"
done
printf '  %-26s %16s XLM\n' "total" "$(xlm "$total")"

if ! $SEND; then
  echo "Prices only. Run with --send to pay."
  exit 0
fi
if ((total > MAX_STROOPS)); then
  echo "Total is above MAX_XLM=$MAX_XLM. Nothing sent." >&2
  exit 1
fi
spent=0
for n in "${!NAMES[@]}"; do
  # Price again just before paying: it can move between calls.
  # shellcheck disable=SC2086
  fee=$(price ${TARGETS[$n]}) || { echo "could not price ${NAMES[$n]}; stopped" >&2; exit 1; }
  if ((spent + fee > MAX_STROOPS)); then
    echo "Price rose above MAX_XLM=$MAX_XLM. Stopped before ${NAMES[$n]}." >&2
    exit 1
  fi
  # shellcheck disable=SC2086
  extend ${TARGETS[$n]}
  spent=$((spent + fee))
done
echo "Renewed. Spent at most $(xlm "$spent") XLM."
