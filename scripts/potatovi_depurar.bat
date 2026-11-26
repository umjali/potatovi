@echo off
title PotatoVI - Depurar (Diag + DRED, 480p, 100%% Offline)
echo Iniciando PotatoVI em modo DIAGNOSTICO [DRED + 480p + 100%% Offline]...
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0potatovi_run.ps1" -Diag
pause
