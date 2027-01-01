@echo off
rem Saves short 4K films of the example board and writes how long each took in resultado-clips-4k.txt, beside this file.
setlocal
cd /d "%~dp0"
title Medir clips 4K
if not exist "app\sexcrandr-venv\Scripts\python.exe" (
  echo Pon "Medir clips 4K.cmd" y "medir-clips.py" en la carpeta donde esta "Probar Backplane", y vuelve a abrirlo.
  pause
  exit /b 1
)
echo Cierra Backplane y deja la laptop conectada a la corriente. Tarda unos minutos.
echo.
"app\sexcrandr-venv\Scripts\python.exe" -I -X utf8 "medir-clips.py"
echo.
if exist "resultado-clips-4k.txt" echo Listo. Manda el archivo resultado-clips-4k.txt de esta carpeta.
pause
