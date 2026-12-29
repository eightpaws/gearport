@echo off
setlocal enabledelayedexpansion

rem ============================================================================
rem  package-release-0.4-alpha.cmd - portable zip package of Gearport
rem  0.4.0-alpha.
rem
rem  Full release pipeline for the 0.4-alpha release (this script builds):
rem    [1/7] build release binaries (scripts\build-release.cmd) and the
rem          openlogi-overlay exe, stage all four into dist\;
rem    [2/7] require the staged artifacts + installation marker;
rem    [3/7] stage into dist\stage\ (bin\gearport.exe, OpenLogi.exe, the
rem          agent/overlay exes, MANIFEST.txt, openlogi-installation.json);
rem    [4/7] recompute SHA256SUMS.txt over the staged copies, so the sums
rem          vouch for what actually entered the archive;
rem    [5/7] archive to dist\gearport-0.4.0-alpha.zip (Compress-Archive);
rem    [6/7] verify: extract, re-hash every entry against SHA256SUMS.txt,
rem          write the dist\gearport-0.4.0-alpha.zip.sha256 sidecar;
rem    [7/7] smoke from dist\: GUI exe stays alive; gearport.exe
rem          devices --json answers RC=0 with valid JSON; and the leak
rem          check - MANIFEST.txt / SHA256SUMS.txt / the .sha256 sidecar
rem          carry no hostname, no username, no absolute build path.
rem
rem  Version naming: 0.4-alpha is the release working name; the workspace
rem  version in Cargo.toml stays 0.9.0 (fork inheritance), same convention
rem  as 0.2/0.2.1/0.3-alpha (see docs/reports/0.3-release.md).
rem
rem  Layout mirrors packaging\windows\OpenLogi.wxs and the CI portable zip:
rem  the CLI lives in bin\ so the case-insensitive OpenLogi.exe (GUI) and
rem  gearport.exe (CLI) names never collide in one directory.
rem
rem  Usage:
rem      scripts\package-release-0.4-alpha.cmd [--dry-run]
rem
rem  --dry-run prints the plan and writes nothing.
rem
rem  Exit codes: 0 = built, packaged, verified; 1 = failed step;
rem  2 = usage error.
rem ============================================================================

cd /d "%~dp0.."

set VERSION=0.4.0-alpha
set ZIPNAME=gearport-%VERSION%.zip
set DIST=dist
set ZIP=%DIST%\%ZIPNAME%
set STAGE=%DIST%\stage
set VERIFYDIR=%DIST%\verify
set INSTALLJSON=packaging\windows\openlogi-installation.json
set MSVC=D:\work\gearport\cargo-msvc.cmd
set RELEASE_DIR=target\release
set SMEXE=%DIST%\openlogi-desktop.exe
set CLIEXE=%DIST%\gearport.exe

set DRY=0
if /i "%~1"=="--dry-run" set DRY=1
if /i "%~1"=="/dry-run" set DRY=1
if not "%~1"=="" if "%DRY%"=="0" (
    echo usage: %~nx0 [--dry-run]
    exit /b 2
)

echo ============================================================================
echo  package-release %VERSION%: %ZIP%
echo ============================================================================

if "%DRY%"=="1" (
    echo.
    echo dry-run: would build the release ^(cli, desktop, agent, overlay^),
    echo       stage into %STAGE%\, recompute SHA256SUMS.txt, archive %ZIP%,
    echo       verify by extract+re-hash, write %ZIP%.sha256, smoke the GUI
    echo       and devices --json, and check the text artifacts for host/user
    echo       names and absolute paths. Nothing written.
    exit /b 0
)

rem ---------------------------------------------------------------------------
echo [1/7] build release binaries + overlay
call "%~dp0build-release.cmd"
if errorlevel 1 goto :fail
call "%MSVC%" build --release -p openlogi-overlay --bin openlogi-overlay
if errorlevel 1 goto :fail
if not exist "%RELEASE_DIR%\openlogi-overlay.exe" goto :fail
copy /y "%RELEASE_DIR%\openlogi-overlay.exe" "%DIST%\openlogi-overlay.exe" >nul
if errorlevel 1 goto :fail
echo       overlay staged: %DIST%\openlogi-overlay.exe

rem ---------------------------------------------------------------------------
echo.
echo [2/7] artifacts required in %DIST%\
set MISSING=0
call :check "%DIST%\gearport.exe"
call :check "%DIST%\openlogi-desktop.exe"
call :check "%DIST%\openlogi-agent.exe"
call :check "%DIST%\openlogi-overlay.exe"
call :check "%DIST%\MANIFEST.txt"
call :check "%INSTALLJSON%"
if not "!MISSING!"=="1" goto :stage
echo.
echo package-release FAILED: required artifact missing (build step above).
exit /b 1

:stage
echo.
echo [3/7] staging in %STAGE%\
if exist "%STAGE%" rd /s /q "%STAGE%"
mkdir "%STAGE%\bin" >nul
copy /y "%DIST%\gearport.exe" "%STAGE%\bin\gearport.exe" >nul
if errorlevel 1 goto :fail
copy /y "%DIST%\openlogi-desktop.exe" "%STAGE%\OpenLogi.exe" >nul
if errorlevel 1 goto :fail
copy /y "%DIST%\openlogi-agent.exe" "%STAGE%\openlogi-agent.exe" >nul
if errorlevel 1 goto :fail
copy /y "%DIST%\openlogi-overlay.exe" "%STAGE%\openlogi-overlay.exe" >nul
if errorlevel 1 goto :fail
copy /y "%DIST%\MANIFEST.txt" "%STAGE%\MANIFEST.txt" >nul
if errorlevel 1 goto :fail
copy /y "%INSTALLJSON%" "%STAGE%\openlogi-installation.json" >nul
if errorlevel 1 goto :fail
set "STAGEDIR=%CD%\%STAGE%"
powershell -NoProfile -NoLogo -Command "$n=(Get-ChildItem -LiteralPath $env:STAGEDIR -Recurse -File).Count; if ($n -ne 6) { Write-Error ('expected 6 staged files, found ' + $n + ' - a name collision dropped one'); exit 1 }"
if errorlevel 1 goto :fail
for %%F in ("%STAGE%\*.*" "%STAGE%\bin\*.*") do echo       staged: %%~nxF

echo.
echo [4/7] hashing staged files (SHA256SUMS.txt)
powershell -NoProfile -NoLogo -Command "$ErrorActionPreference='Stop'; $root=$env:STAGEDIR; Get-ChildItem -LiteralPath $root -Recurse -File | Sort-Object FullName | ForEach-Object { $rel = $_.FullName.Substring($root.Length + 1).Replace('\','/'); '{0}  {1}' -f (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash, $rel } | Set-Content -LiteralPath (Join-Path $root 'SHA256SUMS.txt') -Encoding ascii"
if errorlevel 1 goto :fail
type "%STAGE%\SHA256SUMS.txt"

echo.
echo [5/7] archiving %ZIP%
if exist "%ZIP%" del /q "%ZIP%"
set "ZIPPATH=%CD%\%ZIP%"
powershell -NoProfile -NoLogo -Command "$ErrorActionPreference='Stop'; Compress-Archive -Path (Join-Path $env:STAGEDIR '*') -DestinationPath $env:ZIPPATH -CompressionLevel Optimal"
if errorlevel 1 goto :fail

echo.
echo [6/7] verifying the archive and writing the sidecar hash
set "VERIFYPATH=%CD%\%VERIFYDIR%"
powershell -NoProfile -NoLogo -Command "$ErrorActionPreference='Stop'; Add-Type -AssemblyName System.IO.Compression.FileSystem; if (Test-Path -LiteralPath $env:VERIFYPATH) { Remove-Item -Recurse -Force $env:VERIFYPATH }; [IO.Compression.ZipFile]::ExtractToDirectory($env:ZIPPATH, $env:VERIFYPATH); $root=$env:VERIFYPATH; $sums=@{}; Get-Content -LiteralPath (Join-Path $root 'SHA256SUMS.txt') | ForEach-Object { $p=$_ -split '  ',2; $sums[$p[1]]=$p[0] }; $bad=@(); Get-ChildItem -LiteralPath $root -Recurse -File | ForEach-Object { $rel=$_.FullName.Substring($root.Length+1).Replace('\','/'); if ($rel -eq 'SHA256SUMS.txt') { return }; $actual=(Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash; if (-not $sums.ContainsKey($rel) -or $sums[$rel] -ne $actual) { $bad += $rel } }; if ($bad.Count -gt 0) { throw ('hash mismatch: ' + ($bad -join ', ')) }; $entries=@(Get-ChildItem -LiteralPath $root -Recurse -File | ForEach-Object { $_.FullName.Substring($root.Length+1).Replace('\','/') } | Sort-Object); Write-Output ('entries: ' + ($entries -join ', ')); $hash=(Get-FileHash -LiteralPath $env:ZIPPATH -Algorithm SHA256).Hash; Set-Content -LiteralPath ($env:ZIPPATH + '.sha256') -Value ($hash + '  ' + $env:ZIPNAME) -Encoding ascii; Write-Output ('sha256: ' + $hash)"
if errorlevel 1 goto :fail

echo.
echo [7/7] smoke + leak check from dist\

rem --- GUI smoke: the staged desktop exe must stay alive for 8 s --------------
tasklist /nh /fi "imagename eq openlogi-desktop.exe" 2>nul | findstr /i "openlogi-desktop" >nul
if not errorlevel 1 (
    echo package-release FAILED: openlogi-desktop.exe is already running; the
    echo single-instance guard would make the smoke exit immediately.
    exit /b 1
)
set "SMOKE=undefined"
for /f "usebackq tokens=* delims=" %%S in (`powershell -NoProfile -NoLogo -Command "$ErrorActionPreference='Stop'; $p = Start-Process -FilePath '%SMEXE%' -PassThru; if ($p.WaitForExit(8000)) { Write-Output ('CRASHED code=' + $p.ExitCode) } else { Write-Output 'ALIVE' }; Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue"`) do set "SMOKE=%%S"
if not "!SMOKE!"=="ALIVE" (
    echo package-release FAILED: GUI smoke: !SMOKE!
    exit /b 1
)
echo       GUI smoke OK: alive after 8 s, terminated.

rem --- CLI smoke: devices --json must answer RC=0 with valid JSON -------------
set "CLIOUT=%DIST%\devices-smoke.json"
set "CLIERR=%DIST%\devices-smoke.err"
if exist "!CLIOUT!" del /q "!CLIOUT!"
if exist "!CLIERR!" del /q "!CLIERR!"
rem stdout (the JSON) and stderr (the inventory note) go to SEPARATE files:
rem merging them (2>1) corrupts the JSON document.
"%CLIEXE%" devices --json > "!CLIOUT!" 2> "!CLIERR!"
set "CLIRC=!errorlevel!"
if not "!CLIRC!"=="0" (
    echo package-release FAILED: devices --json RC=!CLIRC!
    type "!CLIOUT!"
    type "!CLIERR!"
    exit /b 1
)
powershell -NoProfile -NoLogo -Command "$ErrorActionPreference='Stop'; try { $j = Get-Content -LiteralPath '%CLIOUT%' -Raw | ConvertFrom-Json } catch { Write-Error ('devices --json is not valid JSON: ' + $_); exit 1 }; if ($null -eq $j.count) { Write-Error 'devices --json missing count'; exit 1 }; Write-Output ('devices OK: count=' + $j.count + ' source=' + $j.source)"
if errorlevel 1 goto :fail
del /q "!CLIOUT!" 2>nul
del /q "!CLIERR!" 2>nul
echo       devices --json OK.

rem --- leak check: text artifacts carry no host/user names or absolute paths --
set "SIDECAR=%ZIP%.sha256"
powershell -NoProfile -NoLogo -Command "$ErrorActionPreference='Stop'; $files=@('%STAGE%\MANIFEST.txt','%STAGE%\SHA256SUMS.txt','%SIDECAR%'); $pats=@('c:\','d:\','c:/','d:/','megasuper','greensneak','greens~1','gearport-wt','users\','/users'); $hits=@(); foreach ($f in $files) { if (Test-Path -LiteralPath $f) { $low=(Get-Content -LiteralPath $f -Raw).ToLower(); foreach ($p in $pats) { if ($low.Contains($p)) { $hits += ((Split-Path $f -Leaf) + ':' + $p) } } } }; if ($hits.Count -gt 0) { Write-Error ('leak check FAILED: ' + ($hits -join ', ')); exit 1 }; Write-Output ('leak check OK: ' + $files.Count + ' text artifacts, no host/user/path')"
if errorlevel 1 goto :fail

rd /s /q "%STAGE%" 2>nul
rd /s /q "%VERIFYDIR%" 2>nul

echo.
echo package-release OK: %ZIP%
for %%F in ("%ZIP%") do echo       size: %%~zF bytes
type "%ZIP%.sha256"
exit /b 0

:check
if exist "%~1" (echo       OK:      %~1) else (echo       MISSING: %~1& set MISSING=1)
goto :eof

:fail
echo.
echo package-release FAILED - see the errors above.
if exist "%STAGE%" rd /s /q "%STAGE%" 2>nul
if exist "%VERIFYDIR%" rd /s /q "%VERIFYDIR%" 2>nul
if exist "%ZIP%" del /q "%ZIP%" 2>nul
exit /b 1