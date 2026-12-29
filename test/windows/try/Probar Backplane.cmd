@echo off
rem Opens the Backplane of this folder, with its data and settings in "datos" here: an installed Backplane is not touched.
setlocal
set "D=%~dp0"
set "BACKPLANE_HOME=%D%datos"
set "XDG_CONFIG_HOME=%D%datos\ventana"
set "BACKPLANE_HUB_BIN=%D%app\backplane-hub.exe"
set "BACKPLANE_STUDIO_TIMES=%D%datos\3d.log"
set "BACKPLANE_NO_UPDATE=1"
set "BACKPLANE_NO_TAILSCALE=1"
"%D%app\sexcrandr-venv\Scripts\python.exe" -I "%D%app\demo\seed.py" "%D%datos" "%D%app\demo"
if errorlevel 1 (
  echo No se pudo preparar la placa de ejemplo. Copia este mensaje y mandalo.
  pause
  exit /b 1
)
start "" "%D%app\backplane-gpui.exe"
