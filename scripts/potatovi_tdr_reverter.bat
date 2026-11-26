@echo off
title PotatoVI - Reverter TdrDelay (Padrao 2s)
reg delete "HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers" /v TdrDelay /f
reg delete "HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers" /v TdrDdiDelay /f
echo Concluido. Reinicie o PC para restaurar o padrao de 2s.
pause
