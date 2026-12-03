@echo off
chcp 65001 >nul
cd /d "%~dp0"
del /q "yt-dz.old.exe" >nul 2>&1

if not exist "yt-dz.exe" (
    where cargo >nul 2>nul
    if errorlevel 1 (
        echo Не найден yt-dz.exe и Rust ^(cargo^).
        echo Скачайте готовый yt-dz.exe или установите Rust: https://rustup.rs
        pause
        exit /b 1
    )
    echo Сборка yt-dz.exe...
    cargo build --release --manifest-path "app\Cargo.toml"
    if errorlevel 1 (
        pause
        exit /b 1
    )
    copy /y "app\target\release\yt-dz.exe" "yt-dz.exe" >nul
)

"yt-dz.exe" %*
if errorlevel 1 pause
