@echo off
setlocal
cd /d "%~dp0"
cargo test --locked || exit /b 1
cargo build --release --locked || exit /b 1
start "" /wait ".\target\release\Vibra.exe" --self-test
if errorlevel 1 exit /b 1
if not exist dist mkdir dist
copy /y "target\release\Vibra.exe" "dist\Vibra.exe" || exit /b 1
echo Built dist\Vibra.exe
