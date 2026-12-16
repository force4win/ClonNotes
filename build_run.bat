@echo off
setlocal

rem Compila ClonNotes en modo release y lo inicia.
rem Uso: build_run.bat  (doble clic o desde una consola)

cd /d "%~dp0"

where cargo >nul 2>nul
if errorlevel 1 (
    echo [ERROR] No se encontro "cargo". Instala Rust desde https://rustup.rs
    pause
    exit /b 1
)

echo Compilando ClonNotes (release)...
cargo build --release
if errorlevel 1 (
    echo.
    echo [ERROR] La compilacion fallo. Revisa los mensajes de arriba.
    pause
    exit /b 1
)

set "EXE=%~dp0target\release\clonnotes.exe"
if not exist "%EXE%" (
    echo [ERROR] No se encontro "%EXE%".
    pause
    exit /b 1
)

echo Iniciando ClonNotes...
start "" "%EXE%"
exit /b 0
