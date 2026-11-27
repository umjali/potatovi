@echo off
title PotatoVI - Jogar com RTX (480p, Interiores Iluminados, 100%% Offline)
echo Iniciando PotatoVI COM RAY TRACING (480p - Texturas 256px - BVH ON - 100%% Offline)...
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0potatovi_run.ps1" -RayTracing
pause
