@echo off
setlocal enabledelayedexpansion

rem ============================================================================
rem  package-msi.cmd - build Gearport's per-user Windows MSI installer.
rem
rem  Uses the workspace version from Cargo.toml (e.g. 0.1.0) and the
rem  release binaries staged in dist\ (run scripts\package-release-0.1.0.cmd
rem  or scripts\build-release.cmd first). Outputs:
rem    dist\gearport-<version>-windows-x86_64.msi
rem    dist\SHA256SUMS   (one "<hash>  <file>" line per release asset)
rem
rem  Requires WiX v6 (`wix` on PATH) with WixToolset.UI.wixext and
rem  WixToolset.Util.wixext 6.x, or WIX_EXE set to wix.exe. Never downloads
rem  anything.
rem
rem  Local draft path: the MSI built here is NOT Authenticode-signed and
rem  must not be published. Signed release artifacts are produced by the
rem  CI workflows only.
rem ============================================================================

cd /d "%~dp0.."

set "VERSION="
for /f "tokens=3 delims= " %%V in ('findstr /b /c:"version = " Cargo.toml') do if not defined VERSION set "VERSION=%%~V"
if "%VERSION%"=="" (
    echo failed to read version from Cargo.toml
    exit /b 1
)

rem MSI ProductVersion is numeric: 0.1.2-beta.5 -> 0.1.2.5 (build N),
rem matching xtask BuildVersion used by the CI release path.
set "MSI_VERSION=%VERSION:-beta.=.%"

set DIST=dist
set MSI=%DIST%\gearport-%VERSION%-windows-x86_64.msi
set WIX=%WIX_EXE%
if "%WIX%"=="" if exist "D:\work\tools\wix\wix.exe" set WIX=D:\work\tools\wix\wix.exe
if "%WIX%"=="" set WIX=wix

for %%f in (gearport.exe gearport-desktop.exe gearport-agent.exe gearport-overlay.exe) do (
    if not exist "%DIST%\%%f" (
        echo MISSING: %DIST%\%%f - run release packaging first
        exit /b 1
    )
)

echo [1/3] building %MSI%
"%WIX%" build packaging\windows\Gearport.wxs -arch x64 ^
    -d Version=%MSI_VERSION% ^
    -d ExeFile=%CD%\%DIST%\gearport-desktop.exe ^
    -d AgentExeFile=%CD%\%DIST%\gearport-agent.exe ^
    -d OverlayExeFile=%CD%\%DIST%\gearport-overlay.exe ^
    -d CliExeFile=%CD%\%DIST%\gearport.exe ^
    -ext WixToolset.UI.wixext -ext WixToolset.Util.wixext ^
    -o "%CD%\%MSI%"
if errorlevel 1 (
    echo wix build failed
    exit /b 1
)

echo [2/3] hashing
powershell -NoProfile -Command "$h=(Get-FileHash -Algorithm SHA256 'dist\gearport-%VERSION%-windows-x86_64.msi').Hash.ToLower(); Set-Content -Encoding ascii 'dist\SHA256SUMS' ($h + '  gearport-%VERSION%-windows-x86_64.msi')"
if errorlevel 1 exit /b 1

echo [3/3] done
dir "%MSI%"
type "%DIST%\SHA256SUMS"
exit /b 0
