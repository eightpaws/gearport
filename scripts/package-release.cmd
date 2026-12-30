@echo off
setlocal enabledelayedexpansion

rem ============================================================================
rem  package-release.cmd - portable zip package of the release artifacts.
rem
rem  Builds dist\gearport-0.1.zip from dist\ (staged by
rem  scripts\build-release.cmd): gearport.exe, gearport-desktop.exe,
rem  MANIFEST.txt, plus a fresh SHA256SUMS.txt - SHA-256 recomputed at
rem  packaging time over the staged copies, so the sums vouch for what
rem  actually entered the archive. The archive itself is verified by
rem  extracting it and re-hashing every entry. dist\gearport-0.1.zip.sha256
rem  carries the archive's own SHA-256 for distribution checks.
rem
rem  Requirements (checked, never assumed):
rem    - dist\gearport.exe, dist\gearport-desktop.exe, dist\MANIFEST.txt;
rem      run scripts\build-release.cmd first - this script never builds.
rem    - PowerShell 5+ (Compress-Archive, Get-FileHash).
rem
rem  dist\ is build output, not source, and stays out of git.
rem  The artifacts carry no host/checkout data: the manifest from
rem  build-release.cmd is packaged as-is; SHA256SUMS.txt records file
rem  names only.
rem
rem  Exit codes: 0 = package built and verified, 1 = prerequisite missing,
rem  packaging failed, or verification failed.
rem ============================================================================

cd /d "%~dp0.."

set DIST=dist
set ZIPNAME=gearport-0.1.zip
set ZIP=%DIST%\%ZIPNAME%
set STAGE=%DIST%\stage
set VERIFYDIR=%DIST%\verify

echo [1/5] prerequisites in %DIST%\
set MISSING=0
if not exist "%DIST%\gearport.exe" (
    echo       MISSING: %DIST%\gearport.exe
    set MISSING=1
)
if not exist "%DIST%\gearport-desktop.exe" (
    echo       MISSING: %DIST%\gearport-desktop.exe
    set MISSING=1
)
if not exist "%DIST%\gearport-agent.exe" (
    echo       MISSING: %DIST%\gearport-agent.exe
    set MISSING=1
)
if not exist "%DIST%\MANIFEST.txt" (
    echo       MISSING: %DIST%\MANIFEST.txt
    set MISSING=1
)
if "!MISSING!"=="1" (
    echo package-release FAILED: run scripts\build-release.cmd first.
    exit /b 1
)
echo       prerequisites OK: gearport.exe, gearport-desktop.exe, gearport-agent.exe, MANIFEST.txt.

echo [2/5] staging artifacts in %STAGE%\
if exist "%STAGE%" rd /s /q "%STAGE%"
mkdir "%STAGE%"
copy /y "%DIST%\gearport.exe" "%STAGE%\" >nul
if errorlevel 1 goto :fail
copy /y "%DIST%\gearport-desktop.exe" "%STAGE%\" >nul
if errorlevel 1 goto :fail
copy /y "%DIST%\gearport-agent.exe" "%STAGE%\" >nul
if errorlevel 1 goto :fail
copy /y "%DIST%\MANIFEST.txt" "%STAGE%\" >nul
if errorlevel 1 goto :fail

echo [3/5] hashing staged files (SHA256SUMS.txt)
set "STAGEDIR=%CD%\%STAGE%"
powershell -NoProfile -NoLogo -Command "$ErrorActionPreference='Stop'; Get-ChildItem -LiteralPath $env:STAGEDIR -File | Sort-Object Name | ForEach-Object { '{0}  {1}' -f (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash, $_.Name } | Set-Content -LiteralPath (Join-Path $env:STAGEDIR 'SHA256SUMS.txt') -Encoding ascii"
if errorlevel 1 goto :fail
type "%STAGE%\SHA256SUMS.txt"

echo [4/5] archiving %ZIP%
if exist "%ZIP%" del /q "%ZIP%"
set "ZIPPATH=%CD%\%ZIP%"
powershell -NoProfile -NoLogo -Command "$ErrorActionPreference='Stop'; Compress-Archive -Path (Join-Path $env:STAGEDIR '*') -DestinationPath $env:ZIPPATH -CompressionLevel Optimal"
if errorlevel 1 goto :fail

echo [5/5] verifying the archive and writing the sidecar hash
set "VERIFYPATH=%CD%\%VERIFYDIR%"
powershell -NoProfile -NoLogo -Command "$ErrorActionPreference='Stop'; Add-Type -AssemblyName System.IO.Compression.FileSystem; $expected = @('gearport.exe','gearport-desktop.exe','gearport-agent.exe','MANIFEST.txt','SHA256SUMS.txt'); $zip = [IO.Compression.ZipFile]::OpenRead($env:ZIPPATH); $names = @($zip.Entries | ForEach-Object { $_.FullName }); $zip.Dispose(); $missing = @($expected | Where-Object { $names -notcontains $_ }); if ($missing.Count -gt 0) { throw ('zip entries missing: ' + ($missing -join ', ')) }; if (Test-Path -LiteralPath $env:VERIFYPATH) { Remove-Item -Recurse -Force $env:VERIFYPATH }; [IO.Compression.ZipFile]::ExtractToDirectory($env:ZIPPATH, $env:VERIFYPATH); $sums = @{}; Get-Content -LiteralPath (Join-Path $env:VERIFYPATH 'SHA256SUMS.txt') | ForEach-Object { $parts = $_ -split '  ', 2; $sums[$parts[1]] = $parts[0] }; $bad = @(); Get-ChildItem -LiteralPath $env:VERIFYPATH -File | Where-Object { $_.Name -ne 'SHA256SUMS.txt' } | ForEach-Object { $actual = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash; if (-not $sums.ContainsKey($_.Name) -or $sums[$_.Name] -ne $actual) { $bad += $_.Name } }; if ($bad.Count -gt 0) { throw ('hash mismatch: ' + ($bad -join ', ')) }; Write-Output ('entries: ' + ($names -join ', ')); $hash = (Get-FileHash -LiteralPath $env:ZIPPATH -Algorithm SHA256).Hash; Set-Content -LiteralPath ($env:ZIPPATH + '.sha256') -Value ($hash + '  ' + $env:ZIPNAME) -Encoding ascii; Write-Output ('sha256: ' + $hash)"
if errorlevel 1 goto :fail

rd /s /q "%STAGE%" 2>nul
rd /s /q "%VERIFYDIR%" 2>nul

echo.
echo package-release OK: %ZIP%
for %%F in ("%ZIP%") do echo       size: %%~zF bytes
type "%ZIP%.sha256"
exit /b 0

:fail
echo package-release FAILED - see the errors above.
if exist "%STAGE%" rd /s /q "%STAGE%" 2>nul
if exist "%VERIFYDIR%" rd /s /q "%VERIFYDIR%" 2>nul
if exist "%ZIP%" del /q "%ZIP%" 2>nul
exit /b 1