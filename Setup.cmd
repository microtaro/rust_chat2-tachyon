@echo off
setlocal
"%~dp0rust-chat2.exe" --setup
exit /b %errorlevel%
