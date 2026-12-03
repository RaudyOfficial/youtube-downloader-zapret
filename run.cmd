@echo off
chcp 65001 >nul
cd /d "%~dp0"
del /q "yt-dz.old.exe" >nul 2>&1

where cargo >nul 2>nul
if errorlevel 1 goto run
if not exist "yt-dz.exe" goto build
if not exist "app\target" goto run

echo Проверяем сборку...
cargo build --release --manifest-path "app\Cargo.toml"
if errorlevel 1 (
    echo Сборка не удалась, запускаю существующий yt-dz.exe.
    goto run
)
copy /y "app\target\release\yt-dz.exe" "yt-dz.exe" >nul
goto run

:build
echo Сборка yt-dz.exe...
cargo build --release --manifest-path "app\Cargo.toml"
if errorlevel 1 (
    echo Сборка не удалась. Установите Rust: https://rustup.rs
    echo Или скачайте yt-dz-windows-x64.exe из раздела Releases.
    pause
    exit /b 1
)
copy /y "app\target\release\yt-dz.exe" "yt-dz.exe" >nul

:run
if not exist "yt-dz.exe" (
    echo Не найден yt-dz.exe.
    echo Скачайте yt-dz-windows-x64.exe из раздела Releases или установите Rust: https://rustup.rs
    pause
    exit /b 1
)

"yt-dz.exe" %*
if errorlevel 1 pause
