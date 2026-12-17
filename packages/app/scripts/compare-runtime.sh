#!/bin/bash
# Compare observable outcomes, not time measurements or CPU/GPU speed.
set -euo pipefail
if [ "$#" != 4 ]; then
 printf 'Usage: %s OLD_BINARY NEW_BINARY HOME_PROFILE REPORT_DIRECTORY\n' "$0" >&2
 exit 2
fi
before=$1
after=$2
home=$3
report=$4
script_dir=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$report"
replay=$(mktemp -d "$report/replay.XXXXXX")
cp -R "$home/." "$replay/"
cp "$script_dir/../testdata/examples/replay.json" "$replay/core/session.json"
for side in before after; do
 bin=$before
 if [[ "$side" == after ]]; then bin=$after; fi
 for variant in normal drift replay pond showcase lab annual preview terrarium; do
  set --
  data=$home
  case "$variant" in
   drift) set -- --drift;;
   replay) data=$replay;;
   pond) set -- --trial;;
   showcase) set -- --showcase;;
   lab) set -- --material-lab;;
   annual) set -- --new-year;;
   preview) set -- --preview;;
   terrarium) set -- --terrarium;;
  esac
  env -i HOME="$HOME" PATH="/usr/bin:/bin:/opt/homebrew/bin" LANG=C LC_ALL=C /usr/bin/nice -n 10 "$bin" --home "$data" --offline --headless --cpu "$@" >"$report/$side-$variant.log" 2>&1
 done
done
python3 - "$report" <<'PY'
from pathlib import Path
import re, sys
root = Path(sys.argv[1])
def evidence(side, variant):
    log = root / f"{side}-{variant}.log"
    data = log.read_text()
    if variant == "terrarium":
        digest = re.search(r"^720 frames, \d+ steps, digest [0-9a-f]{16}$", data, re.M)
        assert digest, log
        return (digest.group(),)
    outcome = re.search(r"(\d+ ticks, \d+ native frames) in .*?, (digest [0-9a-f]{16}, water in \d+, absorbed \d+, grazed \d+, sand \+\d+ -\d+)", data)
    water = re.search(r"^drips=\d+ pending=\d+$", data, re.M)
    assert outcome and water, log
    return (*outcome.groups(), water.group())
ok = True
for name in "normal drift replay pond showcase lab annual preview terrarium".split():
    a, b = [evidence(side, name) for side in ("before", "after")]
    same = a == b
    ok &= same
    print(("MATCH" if same else "MISMATCH"), name, *b)
    if not same:
        print("previous:", *a)
assert ok, "Runtime outcome diverged"
PY
