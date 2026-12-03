#!/bin/bash
# Screenshots of the Rust edition for the user guide (demo project only). 2026-12-01
export DISPLAY=:77 APPDATA=/tmp/claude-0/appdata
BIN=$(cd "$(dirname "$0")/../.." && pwd)/target/debug/ssi-hra
cp $(cd "$(dirname "$0")/../.." && pwd)/demo/Demo_Infusion_Pump.hra /tmp/Projects/Demo_Infusion_Pump.hra
cp "$APPDATA/SSI HRA/config_rs.json" /tmp/claude-0/cfg.bak
O=/tmp/claude-0/rs
snap() { # name page tab [env...]
  N=$1; PG=$2; TB=$3; shift 3
  cp /tmp/claude-0/cfg.bak "$APPDATA/SSI HRA/config_rs.json"
  env HRA_PAGE=$PG HRA_TAB=$TB "$@" $BIN /tmp/Projects/Demo_Infusion_Pump.hra >/dev/null 2>&1 &
  P=$!; sleep 3.5; import -window root $O/$N.png; kill $P; wait $P 2>/dev/null
}
snap dashboard 0 0
snap project 1 0
for t in 3 4 5 6 7 8 9 10; do snap project_t$t 1 $t; done
snap hazards 2 0
snap analysis_line 3 0 HRA_LINE=1
snap analysis_table 3 0 HRA_FLAT=1
snap checks 4 0
snap risk_charts 5 0
snap rc_hc 6 0
snap actions 7 0
snap risk_matrix 8 0
snap terms_spelling 9 1
snap settings 10 0
snap backup 11 0
snap about 13 0
snap help 12 0
cp /tmp/claude-0/cfg.bak "$APPDATA/SSI HRA/config_rs.json"
$BIN >/dev/null 2>&1 & P=$!; sleep 3; import -window root $O/welcome.png; kill $P; wait $P 2>/dev/null
cp /tmp/claude-0/cfg.bak "$APPDATA/SSI HRA/config_rs.json"
echo done
