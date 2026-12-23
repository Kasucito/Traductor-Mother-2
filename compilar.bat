@echo off
chcp 65001 >nul
title Traductor de MOTHER 2
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0compilar.ps1"
if errorlevel 9009 (
    echo No se encontro PowerShell. Se compila sin barra de progreso.
    cargo build --release
    pause
)
exit /b %ERRORLEVEL%
