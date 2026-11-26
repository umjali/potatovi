@echo off
title PotatoVI - Configurar TdrDelay = 10s (Evitar crash 0x887A0007 na GPU)
echo ============================================================================
echo  Aumentando TdrDelay do Windows de 2s (padrao) para 10s (TdrDdiDelay = 15s)
echo  Execute clicando com o botao direito ^> "Executar como administrador"
echo ============================================================================
reg add "HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers" /v TdrDelay /t REG_DWORD /d 10 /f
reg add "HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers" /v TdrDdiDelay /t REG_DWORD /d 15 /f
if errorlevel 1 (
    echo [ERRO] Execute como administrador.
) else (
    echo [OK] TdrDelay configurado para 10s! Reinicie o PC uma vez para aplicar.
)
pause
