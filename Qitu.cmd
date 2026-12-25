@echo off
rem SPDX-License-Identifier: AGPL-3.0-only
setlocal DisableDelayedExpansion
set "ENTRY=%~dp0dist\Qitu.html"
if not exist "%ENTRY%" set "ENTRY=%~dp0Qitu.html"
if not exist "%ENTRY%" (
  echo Build Qitu first: npm ci ^&^& npm run build
  pause
  exit /b 1
)
for %%B in (
  "%ProgramFiles(x86)%\Microsoft\Edge\Application\msedge.exe"
  "%ProgramFiles%\Microsoft\Edge\Application\msedge.exe"
  "%ProgramFiles%\Google\Chrome\Application\chrome.exe"
  "%ProgramFiles(x86)%\Google\Chrome\Application\chrome.exe"
  "%LocalAppData%\Google\Chrome\Application\chrome.exe"
) do if exist "%%~B" (
  set "BROWSER=%%~B"
  goto launch
)
start "" "%ENTRY%"
exit /b

:launch
rem Capture paths before enabling delayed expansion so literal ! survives.
setlocal EnableDelayedExpansion
set "APPURL=file:///!ENTRY:\=/!"
set "APPURL=!APPURL:%%=%%25!"
set "APPURL=!APPURL:#=%%23!"
set "APPURL=!APPURL: =%%20!"
start "" "!BROWSER!" "--app=!APPURL!"
