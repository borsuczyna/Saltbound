@echo off
rem Builds (release) and launches Saltbound. Extra arguments are forwarded, e.g. run.bat --quality ultra
cd /d "%~dp0"
cargo run --release -- %*
