#!/bin/bash
# check.sh FOLDER SHOTS: opens a copy of the folder as a person does ("Probar Backplane"), then walks its board with a scripted window, with pictures.
set -u
src=$1 shots=$(realpath "$2") here=$(cd "$(dirname "$0")" && pwd)
work=$(cygpath -u "$RUNNER_TEMP")/prueba; cp -r "$src" "$work"; cd "$work" || exit 1
powershell -NoProfile -Command "Set-DisplayResolution -Width 1920 -Height 1080 -Force" > /dev/null 2>&1 || true
shot() { powershell -NoProfile -ExecutionPolicy Bypass -File "$(cygpath -w "$here/../rig/shot.ps1")" -Out "$(cygpath -w "$shots/$1.png")"; }
live() { powershell -NoProfile -Command "@(Get-CimInstance Win32_Process | Where-Object { \$_.CommandLine -like '*--live-sim*' -and \$_.Name -like 'backplane-hub*' }).Count" | tr -d '\r'; }
fail() { echo "::error::$*"; shot fallo; cp datos/hub.log "$shots/" 2>/dev/null; tail -40 launcher.log datos/hub.log client.log 2>/dev/null; exit 1; }
# the boards of the folder opened from nothing by the KiCad that a person installs: one saved by a newer KiCad has no realistic 3D for them
kc=$(ls -d "/c/Program Files/KiCad"/*/bin/kicad-cli.exe | tail -1); echo "KiCad $("$kc" version)"
prepare() { app/sexcrandr-venv/Scripts/python.exe -I app/sexcrandr-py/cli.py prepare --pcb "$(cygpath -w "$1")" --kicad-cli "$(cygpath -w "$kc")" --force; }
mkdir -p nuevas; cp -r app/demo/{pic_programmer,destellador,boton} nuevas/
one_new() { prepare "$PWD/nuevas/$1/$1.kicad_pcb" > nuevas/$1.txt 2> nuevas/$1-err.txt; }
one_new destellador   # alone: the first makes KiCad's settings
one_new pic_programmer & one_new boton & wait
for b in pic_programmer destellador boton; do grep -q '"scene_json"' nuevas/$b.txt && echo "prepared from nothing: $b" || { tail -20 nuevas/$b-err.txt; echo "::error::$b is not prepared by this KiCad"; exit 1; }; done
app/sexcrandr-venv/Scripts/python.exe -I -X utf8 "$(cygpath -w "$here/livetry.py")" "$(cygpath -w "$PWD/app/backplane-hub.exe")" "$(cygpath -w "$(dirname "$(dirname "$kc")")")" > livetry.txt 2>&1; cat livetry.txt
grep -q "alive after 20 s: True" livetry.txt || { echo "::error::no circuit can be worked with this KiCad"; exit 1; }
# a computer with old model variables that lead nowhere, as an earlier KiCad leaves them
mkdir -p viejo; for n in 6 7 8 9 10; do export KICAD${n}_3DMODEL_DIR="$(cygpath -m "$PWD/viejo")"; done
powershell -NoProfile -Command "& '.\\Probar Backplane.cmd'; exit \$LASTEXITCODE" > launcher.log 2>&1 < /dev/null || fail "the launcher answered $?"
for i in $(seq 120); do [ -s datos/token ] && [ -s datos/hub.lock ] && break; sleep 1; done
echo "hub.lock: $(cat datos/hub.lock)"
port=$(awk '{print $2; exit}' datos/hub.lock); [ -n "$port" ] || fail "no hub"
curl -fsS "http://127.0.0.1:$port/hello" | head -c 300 || fail "the hub does not answer"; echo
sleep 15; shot 0-abre
cp "$here/${WALK:-walk}.json" walk.json; mkdir -p cfg/backplane-gpui; echo '{"lang":"es"}' > cfg/local.json
[ -n "${WALK:-}" ] || BACKPLANE_GPUI_LOCAL=$(cygpath -w "$PWD/cfg/local.json") XDG_CONFIG_HOME=$(cygpath -w "$PWD/cfg") BACKPLANE_GPUI_SIZE=1600x950 app/sexcrandr-venv/Scripts/python.exe -I "$(cygpath -w "$here/first.py")" "$port" "$(cygpath -w "$shots")" || tail -20 first.log
BACKPLANE_GPUI_LOCAL=$(cygpath -w "$PWD/cfg/local.json") XDG_CONFIG_HOME=$(cygpath -w "$PWD/cfg") BACKPLANE_GPUI_SIZE=1600x950 \
  BACKPLANE_STUDIO_TIMES=$(cygpath -w "$PWD/walk-3d.log") app/backplane-gpui.exe --url "ws://127.0.0.1:$port" --token-file "$(cygpath -w datos/token)" --theme dark --script walk.json --exit-after 2400 > client.log 2>&1 & c=$!
for m in $(grep -oE '"mark": *"[^"]+"' walk.json | cut -d'"' -f4); do
  for i in $(seq 420); do grep -q "\"$m\"" client.log && break; kill -0 $c 2>/dev/null || fail "the window closed before $m"; sleep 1; done
  [ "$m" = 5d-otra-vez ] || sleep 1
  shot "$m"; case $m in 5*) echo "$m: $(tasklist //FI 'IMAGENAME eq backplane-sexcrandr.exe' //NH | grep -c sexcrandr) renderer running";; esac
  case $m in 5-3d) hand="1410 470";; 5a-clic) hand="1200 780 160 0";; *) hand=;; esac   # a part clicked, then the view turned from beside the board
  [ -z "$hand" ] || powershell -NoProfile -ExecutionPolicy Bypass -File "$(cygpath -w "$here/mouse.ps1")" $hand
  [ "$m" != 5d-otra-vez ] || powershell -NoProfile -ExecutionPolicy Bypass -File "$(cygpath -w "$here/keys.ps1")" 188   # Ctrl and the comma, over the 3D
  case $m in 5a-arrastre) turn="15 in";; 5b-cerca) turn="25 out";; *) turn=;; esac   # the lamps, close and then far
  [ -z "$turn" ] || powershell -NoProfile -ExecutionPolicy Bypass -File "$(cygpath -w "$here/wheel.ps1")" 1348 512 $turn
  case $m in
    5h-piezas) for i in $(seq 120); do [ "$(grep -oE "the scene is here|first picture$" walk-3d.log | tail -1)" = "first picture" ] && break; sleep 2; done; sleep 3; shot 5h-0-listo
      echo "--- the parts by hand; $(live) simulating"; tail -4 walk-3d.log; timeout 400 app/sexcrandr-venv/Scripts/python.exe -I -X utf8 "$(cygpath -w "$here/hands.py")" client.log "$(cygpath -w "$shots")" 2>&1;;
    5i-tomas) echo "--- shots played live"; grep -a '"power_live' client.log | tail -4 | cut -c1-300
      app/sexcrandr-venv/Scripts/python.exe -I app/sexcrandr-py/cli.py prepare --pcb "$(cygpath -w "$PWD/placa-boton/boton.kicad_pcb")" --kicad-cli "$(cygpath -w "$(ls -d "/c/Program Files/KiCad"/*/bin/kicad-cli.exe | tail -1)")" > boton.txt 2> boton-err.txt; echo "prepare: $?"
      b=$(app/sexcrandr-venv/Scripts/python.exe -I -c "import json; print(json.loads([x for x in open('boton.txt',encoding='utf-8') if x.startswith('{')][-1])['scene_json'])")
      timeout 170 app/sexcrandr-venv/Scripts/python.exe -I -X utf8 "$(cygpath -w "$here/tomas.py")" "$b" "$(cygpath -w "$shots")" 2>&1; echo "shots: $?";;
  esac
done
echo "with another board in view: $(live) simulating"
kill $c 2>/dev/null; sleep 8; echo "window closed: $(tasklist //FI 'IMAGENAME eq backplane-sexcrandr.exe' //NH | grep -c sexcrandr) renderer running"; grep -a "Adapter" client.log datos/hub.log | head -3
echo "--- 3d.log"; cat walk-3d.log
[ -z "${WALK:-}" ] || { grep -a "power_live\|SexyRendr" client.log | cut -c1-250; exit 0; }   # a short one: only its own part of the board
echo "--- a board saved by a newer KiCad says so"
tasklist //FI 'IMAGENAME eq backplane-gpui.exe' //NH; for w in $(tasklist //FI 'IMAGENAME eq backplane-gpui.exe' //NH //FO CSV | cut -d'"' -f4 | grep -E '^[0-9]+$'); do taskkill //PID $w //T //F; done; sleep 3   # the walk's own window, should it still be there
sed -i 's/(version 20260206)/(version 20991231)/; s/(generator_version "10.0")/(generator_version "11.0")/' placa-boton/boton.kicad_pcb
echo '[{"select":2},{"wait":3000},{"view":"3d"},{"wait":45000},{"mark":"8a-kicad-mas-nuevo"},{"wait":9000}]' > nuevo.json
BACKPLANE_GPUI_LOCAL=$(cygpath -w "$PWD/cfg/local.json") XDG_CONFIG_HOME=$(cygpath -w "$PWD/cfg") BACKPLANE_GPUI_SIZE=1600x950 \
  app/backplane-gpui.exe --url "ws://127.0.0.1:$port" --token-file "$(cygpath -w datos/token)" --theme dark --script nuevo.json --exit-after 120 > nuevo.log 2>&1 & c=$!
for i in $(seq 110); do grep -q '"8a-kicad-mas-nuevo"' nuevo.log && break; kill -0 $c 2>/dev/null || break; sleep 1; done
sleep 2; shot 8a-kicad-mas-nuevo; kill $c 2>/dev/null; grep -a SexyRendr nuevo.log | cut -c1-250; grep -qa "saved with KiCad 11.0" nuevo.log || echo "::warning::the window was not told why"
echo "--- the renderer by hand"
time timeout 400 app/sexcrandr-venv/Scripts/python.exe -I app/sexcrandr-py/cli.py prepare --pcb "$(cygpath -w "$PWD/placa-de-ejemplo/pic_programmer.kicad_pcb")" --kicad-cli "$(cygpath -w "$kc")" > prep.json 2> prep.txt; echo "prepare: $?"
tail -c 1500 prep.txt; head -c 600 prep.json; echo
scene=$(app/sexcrandr-venv/Scripts/python.exe -I -c "import json,sys; l=[x for x in open('prep.json',encoding='utf-8') if x.startswith('{')][-1]; d=json.loads(l); print(next(v for v in d.values() if isinstance(v,str) and v.endswith('.json')))")
time timeout 400 app/backplane-sexcrandr.exe --scene "$scene" --assets app/sexcrandr-assets --headless --out "$(cygpath -w "$shots/9-sexyrendr.png")" --shot hero --width 1600 --height 900 --samples 16 > draw.txt 2>&1; echo "draw: $?"; tail -30 draw.txt | cut -c1-300
one() { # NAME SCENE SAMPLES
  local t=$SECONDS; timeout 900 app/backplane-sexcrandr.exe --scene "$2" --assets app/sexcrandr-assets --headless --out "$(cygpath -w "$shots/$1.png")" --shot hero --width 960 --height 640 --samples "$3" > draw.txt 2>&1
  echo "$1, $3 samples: exit $?, $((SECONDS - t)) s"; tail -4 draw.txt | cut -c1-300
}
one quieta-1 "$scene" 1; one quieta-32 "$scene" 32
echo "--- films timed, small"; MEDIR_SEGUNDOS=0.1 MEDIR_TAMANO=640x360 MEDIR_LIMITE=60 timeout 480 app/sexcrandr-venv/Scripts/python.exe -I -X utf8 medir-clips.py 2>&1; echo "films timed: $?"
echo "--- extras"; timeout 1500 app/sexcrandr-venv/Scripts/python.exe -I -X utf8 "$(cygpath -w "$here/extras.py")" "$scene" "$(cygpath -w "$shots")" 2>&1; echo "extras: $?"
root=$(cd "$here/../../.." && pwd)
mkdir -p cam; CAMERA_OUT=$(cygpath -w "$PWD/cam") SEXCRANDR=$(cygpath -w "$PWD/app") BP_E2E_KICAD=$(cygpath -w "$(dirname "$(dirname "$kc")")") timeout 900 app/sexcrandr-venv/Scripts/python.exe "$(cygpath -w "$root/test/sexcrandr/camera_test.py")" 2>&1 | tail -25
cp cam/* "$shots/" 2>/dev/null
df -h /c /d; ls -la "$TMP" "$TEMP" | head -40
# the same board where no model is found: every part drawn by the renderer itself
mkdir -p sin; cp -r placa-de-ejemplo/* sin/; sed -i 's#3DMODEL_DIR}/#3DMODEL_DIR}/no-hay/#' sin/pic_programmer.kicad_pcb
app/sexcrandr-venv/Scripts/python.exe -I app/sexcrandr-py/cli.py prepare --pcb "$(cygpath -w "$PWD/sin/pic_programmer.kicad_pcb")" --kicad-cli "$(cygpath -w "$kc")" > sin.json 2> sin.txt; echo "prepare without models: $?"; tail -60 sin.txt
sin=$(app/sexcrandr-venv/Scripts/python.exe -I -c "import json; d=json.loads([x for x in open('sin.json',encoding='utf-8') if x.startswith('{')][-1]); print(d['scene_json'])")
one 10-sin-modelos "$sin" 32
cp client.log datos/hub.log "$shots/"; grep -a SexyRendr datos/hub.log | head; echo '--- hub'; tail -60 datos/hub.log | cut -c1-300; echo '--- window'; grep -E 'SexyRendr|"event":"(first_frame|usable|gpu)"' client.log | cut -c1-300
grep -q '"event":"usable"' client.log || fail "never usable"
grep -E '"found":false' client.log | cut -c1-200 && echo "::warning::a control of the walk was not there"
exit 0
