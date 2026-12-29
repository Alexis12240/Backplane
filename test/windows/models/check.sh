#!/bin/bash
# check.sh DIR: DIR holds bp10, bp17.3 and bp18.1 (Backplane's own KiCad, unpacked) and kc (KiCad's demos). For each KiCad's command line: the parts of
# pic_programmer that SexyRendr's scene has no 3D model for.
set -u
cd "$1" || exit 1
export PYTHONDONTWRITEBYTECODE=1
one() { # NAME CLI [VAR=VALUE...]
  local name=$1 cli=$2; shift 2
  rm -rf board; cp -r kc/demos/pic_programmer board
  echo "--- $name: $cli"
  env "$@" python -I "$(cygpath -w "${prep:-$GITHUB_WORKSPACE/deploy/sexcrandr}/cli.py")" prepare --force --pcb "$(cygpath -w "$PWD/board/pic_programmer.kicad_pcb")" --kicad-cli "$(cygpath -w "$cli")" > out.json 2> err.txt; echo "exit $?"
  grep -v STAGE err.txt | tail -5
  python -c "import json; d=json.loads([l for l in open('out.json',encoding='utf-8') if l.startswith('{')][-1]); s=d.get('standins',[]); print('no model:',len(s),s[:12],d.get('library'))"
}
stock=$(ls -d "/c/Program Files/KiCad"/*/bin/kicad-cli.exe | tail -1)
for d in bp10 bp17.3 bp18.1; do echo "== $d"; find $d -maxdepth 5 \( -name '*kicad-cli*' -o -name 3dmodels \) ; for m in $(find $d -maxdepth 5 -name 3dmodels -type d); do echo "$m: $(ls $m | wc -l) folders, $(find $m -iname '*.step' | wc -l) step"; done; done
one stock "$stock"
mkdir -p empty; bad="$(cygpath -m "$PWD/empty")"; stale=(); for n in 6 7 8 9 10; do stale+=("KICAD${n}_3DMODEL_DIR=$bad"); done
one "stock, stale variables" "$stock" "${stale[@]}"
one "stock, a folder that is gone" "$stock" "KICAD6_3DMODEL_DIR=C:/gone" "KICAD10_3DMODEL_DIR=C:/gone"
# the same without the choice of a library, as it was: what a person saw
cp -r "$GITHUB_WORKSPACE/deploy/sexcrandr" before; sed -i 's/library = model_dirs.choose.*/library = {}/' before/cli.py; prep=$PWD/before
one "before: stock, stale variables" "$stock" "${stale[@]}"
one "before: stock, a folder that is gone" "$stock" "KICAD6_3DMODEL_DIR=C:/gone" "KICAD10_3DMODEL_DIR=C:/gone"
one "before: stock, only an older variable" "$stock" "KICAD8_3DMODEL_DIR=C:/gone"
c=$(ls bp17.3/*/bin/kicad-cli.exe); mv "$(dirname "$c")/../share/kicad/3dmodels" away; one "before: $c without its library" "$c"; mv away "$(dirname "$c")/../share/kicad/3dmodels"
c=$(find bp10 -name 'kicad-cli.exe' | head -1); one "before: bp.10 as it ships, KiCad 10 in Program Files" "$c"
prep=
one "bp.10 as it ships, KiCad 10 in Program Files" "$c"
for c in $(find bp17.3 bp18.1 -name '*kicad-cli.exe'); do one "$c" "$c"; mv "$(dirname "$c")/../share/kicad/3dmodels" away; one "$c without its library" "$c"; mv away "$(dirname "$c")/../share/kicad/3dmodels"; done
