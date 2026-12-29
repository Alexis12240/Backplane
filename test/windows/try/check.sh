#!/bin/bash
# check.sh FOLDER SHOTS: opens a copy of the folder as a person does ("Probar Backplane"), then walks its board with a scripted window, with pictures.
set -u
src=$1 shots=$(realpath "$2") here=$(cd "$(dirname "$0")" && pwd)
work=$(cygpath -u "$RUNNER_TEMP")/prueba; cp -r "$src" "$work"; cd "$work" || exit 1
powershell -NoProfile -Command "Set-DisplayResolution -Width 1920 -Height 1080 -Force" > /dev/null 2>&1 || true
shot() { powershell -NoProfile -ExecutionPolicy Bypass -File "$(cygpath -w "$here/../rig/shot.ps1")" -Out "$(cygpath -w "$shots/$1.png")"; }
fail() { echo "::error::$*"; shot fallo; cp datos/hub.log "$shots/" 2>/dev/null; tail -40 launcher.log datos/hub.log client.log 2>/dev/null; exit 1; }
# a computer with old model variables that lead nowhere, as an earlier KiCad leaves them
mkdir -p viejo; for n in 6 7 8 9 10; do export KICAD${n}_3DMODEL_DIR="$(cygpath -m "$PWD/viejo")"; done
powershell -NoProfile -Command "& '.\\Probar Backplane.cmd'; exit \$LASTEXITCODE" > launcher.log 2>&1 < /dev/null || fail "the launcher answered $?"
for i in $(seq 120); do [ -s datos/token ] && [ -s datos/hub.lock ] && break; sleep 1; done
echo "hub.lock: $(cat datos/hub.lock)"
port=$(awk '{print $2; exit}' datos/hub.lock); [ -n "$port" ] || fail "no hub"
curl -fsS "http://127.0.0.1:$port/hello" | head -c 300 || fail "the hub does not answer"; echo
sleep 15; shot 0-abre
cp "$here/walk.json" walk.json; mkdir -p cfg/backplane-gpui; echo '{"lang":"es"}' > cfg/local.json
BACKPLANE_GPUI_LOCAL=$(cygpath -w "$PWD/cfg/local.json") XDG_CONFIG_HOME=$(cygpath -w "$PWD/cfg") BACKPLANE_GPUI_SIZE=1600x950 \
  app/backplane-gpui.exe --url "ws://127.0.0.1:$port" --token-file "$(cygpath -w datos/token)" --theme dark --script walk.json --exit-after 600 > client.log 2>&1 & c=$!
for m in $(grep -oE '"mark": *"[^"]+"' walk.json | cut -d'"' -f4); do
  for i in $(seq 420); do grep -q "\"$m\"" client.log && break; kill -0 $c 2>/dev/null || fail "the window closed before $m"; sleep 1; done
  sleep 1; shot "$m"
done
kill $c 2>/dev/null
echo "--- the renderer by hand"
kc=$(ls -d "/c/Program Files/KiCad"/*/bin/kicad-cli.exe | tail -1)
time timeout 400 app/sexcrandr-venv/Scripts/python.exe -I app/sexcrandr-py/cli.py prepare --pcb "$(cygpath -w "$PWD/placa-de-ejemplo/pic_programmer.kicad_pcb")" --kicad-cli "$(cygpath -w "$kc")" > prep.json 2> prep.txt; echo "prepare: $?"
tail -c 1500 prep.txt; head -c 600 prep.json; echo
scene=$(app/sexcrandr-venv/Scripts/python.exe -I -c "import json,sys; l=[x for x in open('prep.json',encoding='utf-8') if x.startswith('{')][-1]; d=json.loads(l); print(next(v for v in d.values() if isinstance(v,str) and v.endswith('.json')))")
time timeout 400 app/backplane-sexcrandr.exe --scene "$scene" --assets app/sexcrandr-assets --headless --out "$(cygpath -w "$shots/5-sexyrendr.png")" --shot hero --width 1600 --height 900 --samples 16 > draw.txt 2>&1; echo "draw: $?"; tail -30 draw.txt | cut -c1-300
(sleep 100; echo quit) | timeout 110 app/backplane-sexcrandr.exe --scene "$scene" --assets app/sexcrandr-assets --width 960 --height 640 --serve --raw > serve.bin 2> serve.txt; echo "serve: $?"; ls -la serve.bin; tail -20 serve.txt | cut -c1-300; grep -a -o "^[a-z]* [0-9 ]*[a-z]*$" serve.bin | head
cp client.log datos/hub.log "$shots/"; echo '--- hub'; tail -60 datos/hub.log | cut -c1-300; echo '--- window'; grep -E 'SexyRendr|"event":"(first_frame|usable|gpu)"' client.log | cut -c1-300
grep -q '"event":"usable"' client.log || fail "never usable"
grep -E '"found":false' client.log | cut -c1-200 && echo "::warning::a control of the walk was not there"
exit 0
