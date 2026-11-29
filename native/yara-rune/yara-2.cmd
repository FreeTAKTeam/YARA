@echo off
rem YARA 2.0 (alpha): starts the native client; see yara-2.ps1.
powershell -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "%~dp0yara-2.ps1" %*
