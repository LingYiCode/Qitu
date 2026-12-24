@echo off
rem SPDX-License-Identifier: AGPL-3.0-only
setlocal
set "ENTRY=%~dp0dist\Qitu.html"
if not exist "%ENTRY%" set "ENTRY=%~dp0Qitu.html"
if not exist "%ENTRY%" (
  echo Build Qitu first: npm ci ^&^& npm run build
  pause
  exit /b 1
)
set "APPURL=file:///%ENTRY:\=/%"
for %%B in (
  "%ProgramFiles(x86)%\Microsoft\Edge\Application\msedge.exe"
  "%ProgramFiles%\Microsoft\Edge\Application\msedge.exe"
  "%ProgramFiles%\Google\Chrome\Application\chrome.exe"
  "%ProgramFiles(x86)%\Google\Chrome\Application\chrome.exe"
  "%LocalAppData%\Google\Chrome\Application\chrome.exe"
) do if exist "%%~B" (
  start "" "%%~B" "--app=%APPURL%"
  exit /b 0
)
start "" "%ENTRY%"
