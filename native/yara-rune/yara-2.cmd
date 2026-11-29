@echo off
rem YARA 2.0 (alpha): starts the native client, which runs its bundled daemon and stops it on close.
start "" "%~dp0yara-rune.exe" %*
