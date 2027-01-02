@echo off
rem One board by Backplane's agent, with no window of its own. It leaves resultado.zip here. "--revisar" only looks whether all is in place.
"%~dp0python\python.exe" -I -X utf8 "%~dp0prueba.py" %*
exit /b %errorlevel%
