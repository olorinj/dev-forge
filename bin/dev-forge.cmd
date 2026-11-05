@echo off
if exist "%~dp0..\target\release\dev-forge.exe" (
    "%~dp0..\target\release\dev-forge.exe" %*
) else (
    powershell.exe -ExecutionPolicy Bypass -NoProfile -File "%~dp0dev-forge.ps1" %*
)

