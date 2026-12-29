@echo off
setlocal enabledelayedexpansion

rem ============================================================================
rem  package-release-0.2.cmd - portable zip package of Gearport 0.2.
rem
rem  Builds dist\gearport-0.2.zip from the artifacts staged by
rem  scripts\build-release.cmd (this script never builds):
rem      gearport.exe          -> bin\gearport.exe      (CLI, goes on PATH)
rem      openlogi-desktop.exe  -> OpenLogi.exe          (GUI, product name)
rem      openlogi-agent.exe    -> openlogi-agent.exe    (device I/O, IPC)
rem      openlogi-overlay.exe  -> openlogi-overlay.exe  (Actions Ring host)
rem      MANIFEST.txt          -> MANIFEST.txt          (provenance, as-is)
rem  plus packaging\windows\openlogi-installation.json (the portable
rem  marker) and a fresh SHA256SUMS.txt recomputed at packaging time
rem  over the staged copies, so the sums vouch for what entered the
rem  archive. The archive is verified by extracting it and re-hashing
rem  every entry; dist\gearport-0.2.zip.sha256 carries the archive's
rem  own SHA-256 for distribution checks.
rem
rem  Layout mirrors packaging/windows/OpenLogi.wxs and the CI portable
rem  zip: the CLI lives in bin\ so the case-insensitive OpenLogi.exe
rem  (GUI) and gearport.exe (CLI) names never collide in one directory.
rem
rem  Usage:
rem      scripts\package-release-0.2.cmd [--dry-run]
rem
rem  --dry-run prints the plan (what exists, what would be staged,
rem  hashed, zipped) and writes nothing.
rem
rem  Output carries no host names or user paths: every path printed is
rem  relative to the repo root; the manifest and sums record file
rem  names only.
rem
rem  Exit codes: 0 = package built (or dry-run plan), 1 = missing
rem  artifact or failed step, 2 = usage error.
rem ============================================================================

cd /d "%~dp0.."

set VERSION=0.2.0
set ZIPNAME=gearport-%VERSION%.zip
set DIST=dist
set ZIP=%DIST%\%ZIPNAME%
set STAGE=%DIST%\stage
set VERIFYDIR=%DIST%\verify
set INSTALLJSON=packaging\windows\openlogi-installation.json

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

echo.
echo [1/5] artifacts in %DIST%\
set MISSING=0
call :check "%DIST%\gearport.exe"
call :check "%DIST%\openlogi-desktop.exe"
call :check "%DIST%\openlogi-agent.exe"
call :check "%DIST%\openlogi-overlay.exe"
call :check "%DIST%\MANIFEST.txt"
call :check "%INSTALLJSON%"
if not "!MISSING!"=="1" goto :stage
if "%DRY%"=="1" (
    echo.
    echo dry-run: planned with artifacts missing - nothing written.
    exit /b 0
)
echo.
echo package-release FAILED: run scripts\build-release.cmd first
echo       (the overlay exe must be built as well: cargo-msvc.cmd build --release -p openlogi-overlay --bin openlogi-overlay).
exit /b 1

:stage
echo.
echo [2/5] staging in %STAGE%\
echo       gearport.exe          -^> bin\gearport.exe
echo       openlogi-desktop.exe  -^> OpenLogi.exe
echo       openlogi-agent.exe    -^> openlogi-agent.exe
echo       openlogi-overlay.exe  -^> openlogi-overlay.exe
echo       MANIFEST.txt          -^> MANIFEST.txt
echo       openlogi-installation.json -^> openlogi-installation.json
if "%DRY%"=="1" (
    echo.
    echo [3/5] would recompute SHA256SUMS.txt over the staged copies
    echo       ^^(file names only, no paths^)
    echo.
    echo [4/5] would archive %ZIP% ^(Compress-Archive^)
    echo.
    echo [5/5] would verify: extract, re-hash every entry against
    echo       SHA256SUMS.txt, then write %ZIP%.sha256
    echo.
    echo dry-run: nothing written.
    exit /b 0
)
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
type "%STAGE%\SHA256SUMS.txt" >nul 2>&1

echo.
echo [3/5] hashing staged files
powershell -NoProfile -NoLogo -Command "$ErrorActionPreference='Stop'; $root=$env:STAGEDIR; Get-ChildItem -LiteralPath $root -Recurse -File | Sort-Object FullName | ForEach-Object { $rel = $_.FullName.Substring($root.Length + 1).Replace('\','/'); '{0}  {1}' -f (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash, $rel } | Set-Content -LiteralPath (Join-Path $root 'SHA256SUMS.txt') -Encoding ascii"
if errorlevel 1 goto :fail
type "%STAGE%\SHA256SUMS.txt"

echo.
echo [4/5] archiving %ZIP%
if exist "%ZIP%" del /q "%ZIP%"
set "ZIPPATH=%CD%\%ZIP%"
powershell -NoProfile -NoLogo -Command "$ErrorActionPreference='Stop'; Compress-Archive -Path (Join-Path $env:STAGEDIR '*') -DestinationPath $env:ZIPPATH -CompressionLevel Optimal"
if errorlevel 1 goto :fail

echo.
echo [5/5] verifying the archive and writing the sidecar hash
set "VERIFYPATH=%CD%\%VERIFYDIR%"
powershell -NoProfile -NoLogo -Command "$ErrorActionPreference='Stop'; Add-Type -AssemblyName System.IO.Compression.FileSystem; if (Test-Path -LiteralPath $env:VERIFYPATH) { Remove-Item -Recurse -Force $env:VERIFYPATH }; [IO.Compression.ZipFile]::ExtractToDirectory($env:ZIPPATH, $env:VERIFYPATH); $root=$env:VERIFYPATH; $sums=@{}; Get-Content -LiteralPath (Join-Path $root 'SHA256SUMS.txt') | ForEach-Object { $p=$_ -split '  ',2; $sums[$p[1]]=$p[0] }; $bad=@(); Get-ChildItem -LiteralPath $root -Recurse -File | ForEach-Object { $rel=$_.FullName.Substring($root.Length+1).Replace('\','/'); if ($rel -eq 'SHA256SUMS.txt') { return }; $actual=(Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash; if (-not $sums.ContainsKey($rel) -or $sums[$rel] -ne $actual) { $bad += $rel } }; if ($bad.Count -gt 0) { throw ('hash mismatch: ' + ($bad -join ', ')) }; $entries=@(Get-ChildItem -LiteralPath $root -Recurse -File | ForEach-Object { $_.FullName.Substring($root.Length+1).Replace('\','/') } | Sort-Object); Write-Output ('entries: ' + ($entries -join ', ')); $hash=(Get-FileHash -LiteralPath $env:ZIPPATH -Algorithm SHA256).Hash; Set-Content -LiteralPath ($env:ZIPPATH + '.sha256') -Value ($hash + '  ' + $env:ZIPNAME) -Encoding ascii; Write-Output ('sha256: ' + $hash)"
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
