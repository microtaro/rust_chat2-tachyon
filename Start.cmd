@echo off
setlocal
"%~dp0rust-chat2.exe" %*
if errorlevel 1 (
  echo Check the message above. Run Setup.cmd to verify this folder.
  pause
  exit /b 1
)
