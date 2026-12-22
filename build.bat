@echo off
setlocal
cd /d "%~dp0"
python -m PyInstaller --clean --noconfirm Vibra.spec
exit /b %errorlevel%
