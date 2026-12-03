@echo off
chcp 65001 >nul
cd /d "%~dp0"
del /q "yt-dz.old.exe" >nul 2>&1

where cargo >nul 2>nul
if errorlevel 1 goto run
if not exist "yt-dz.exe" goto build
if not exist "app\target" goto run

echo Checking build...
cargo build --release --manifest-path "app\Cargo.toml"
if errorlevel 1 (
    echo Build failed, starting existing yt-dz.exe.
    goto run
)
copy /y "app\target\release\yt-dz.exe" "yt-dz.exe" >nul
goto run

:build
echo Building yt-dz.exe...
cargo build --release --manifest-path "app\Cargo.toml"
if errorlevel 1 (
    echo Build failed. Install Rust: https://rustup.rs
    echo Or download yt-dz-windows-x64.exe from Releases.
    pause
    exit /b 1
)
copy /y "app\target\release\yt-dz.exe" "yt-dz.exe" >nul

:run
if not exist "yt-dz.exe" (
    echo yt-dz.exe not found.
    echo Download yt-dz-windows-x64.exe from Releases or install Rust: https://rustup.rs
    pause
    exit /b 1
)

"yt-dz.exe" %*
if errorlevel 1 pause
