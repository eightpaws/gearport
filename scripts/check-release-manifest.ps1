<#
.SYNOPSIS
    check-release-manifest.ps1 - validate the staged release artifacts in dist\.

.DESCRIPTION
    Checks the staged build output produced by scripts\build-release.cmd and
    scripts\package-msi.cmd (plus the overlay binary publish-release.cmd
    stages afterwards):

      * dist\MANIFEST.txt exists; its version field is read and, when the
        version field is absent, -Version provides it;
      * when -Version is given and the manifest carries a version field,
        the two must match;
      * the binaries the MSI packages exist in dist\:
          openlogi-desktop.exe   installs as Gearport.exe
          openlogi-agent.exe     installs as gearport-agent.exe
          openlogi-overlay.exe   installs as gearport-overlay.exe
          gearport.exe           installs as bin\gearport.exe (PATH)
        (names per packaging\windows\OpenLogi.wxs);
      * every "name size sha256" record in MANIFEST.txt matches the file on
        disk (size and SHA-256);
      * the MSI file is named gearport-<version>-windows-x86_64.msi and
        exists; when it is missing, other gearport-*.msi files found in
        dist\ are listed so the built version is obvious;
      * SHA256SUMS exists, lists the MSI, and every listed hash matches the
        file on disk.

    Prints one PASS/FAIL line per check plus a summary. Nothing is written
    and nothing outside dist\ is read.

.PARAMETER Dist
    Release staging directory to validate. Defaults to the repository's
    dist\ next to scripts\.

.PARAMETER Version
    Release version to validate (for example 0.1.0). Defaults to the
    version field of dist\MANIFEST.txt; pass it explicitly to validate a
    version the manifest does not vouch for - missing artifacts are then
    reported as expected-not-built.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts\check-release-manifest.ps1

.EXAMPLE
    # validate the artifacts of a different checkout or an older version
    powershell -ExecutionPolicy Bypass -File scripts\check-release-manifest.ps1 `
        -Dist D:\work\gearport\dist -Version 0.1.0

.NOTES
    Exit codes:
      0  all checks passed
      1  at least one check failed (expected artifact missing or mismatched)
      2  the check could not run (no dist directory, no version to check)
#>
[CmdletBinding()]
param(
    [string] $Dist,
    [string] $Version
)

$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
if (-not $Dist) { $Dist = Join-Path $repoRoot 'dist' }
$Dist = [System.IO.Path]::GetFullPath($Dist)

$script:Results = New-Object System.Collections.ArrayList
$script:Failed = 0

function Add-Result {
    param([string] $Name, [bool] $Ok, [string] $Detail)
    $tag = 'FAIL'
    if ($Ok) { $tag = 'PASS' }
    [void]$script:Results.Add(
        [pscustomobject]@{ Tag = $tag; Name = $Name; Detail = $Detail })
    if (-not $Ok) { $script:Failed += 1 }
}

function Get-FileSha256 {
    param([string] $Path)
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash
}

function Finish {
    param([int] $Code)
    foreach ($r in $script:Results) {
        Write-Output ("{0}  {1,-28} {2}" -f $r.Tag, $r.Name, $r.Detail)
    }
    Write-Output ''
    if ($Code -eq 0) {
        Write-Output ("RESULT: {0} PASS, {1} FAIL" -f ($script:Results.Count - $script:Failed), $script:Failed)
    } else {
        Write-Output ("RESULT: {0} PASS, {1} FAIL (exit {2})" -f ($script:Results.Count - $script:Failed), $script:Failed, $Code)
    }
    exit $Code
}

function Fail-Early {
    param([string] $Detail)
    Add-Result 'precondition' $false $Detail
    Write-Output ("FAIL  precondition  {0}" -f $Detail)
    Write-Output ''
    Write-Output 'RESULT: check could not run'
    exit 2
}

Write-Output ("check-release-manifest: dist={0}" -f $Dist)
Write-Output ''

if (-not (Test-Path -LiteralPath $Dist -PathType Container)) {
    Fail-Early ("dist directory not found: {0}" -f $Dist)
}

$manifestPath = Join-Path $Dist 'MANIFEST.txt'
$manifestVersion = $null
$manifestExists = Test-Path -LiteralPath $manifestPath

if ($manifestExists) {
    $found = $false
    foreach ($line in Get-Content -LiteralPath $manifestPath) {
        if ($line -match '^\s*version:\s*(\S+)\s*$') {
            $manifestVersion = $Matches[1]
            $found = $true
            break
        }
    }
    if ($found) {
        Add-Result 'manifest:version' $true ("version {0}" -f $manifestVersion)
    }
    else {
        Add-Result 'manifest:version' $false 'no version field found in MANIFEST.txt'
    }
}

if (-not $Version) {
    if ($manifestVersion) {
        $Version = $manifestVersion
    }
    else {
        Fail-Early 'no version to check: pass -Version or add a version field to MANIFEST.txt'
    }
}

if ($manifestExists -and $manifestVersion -and ($manifestVersion -ine $Version)) {
    Add-Result 'manifest:version' $false ("manifest says {0}, requested {1}" -f $manifestVersion, $Version)
}

# --- staged binaries the MSI needs -------------------------------------
$expectedBinaries = [ordered]@{
    'openlogi-desktop.exe' = 'Gearport.exe'
    'openlogi-agent.exe'   = 'gearport-agent.exe'
    'openlogi-overlay.exe' = 'gearport-overlay.exe'
    'gearport.exe'         = 'bin\gearport.exe'
}
foreach ($staged in $expectedBinaries.Keys) {
    $installed = $expectedBinaries[$staged]
    $path = Join-Path $Dist $staged
    if (Test-Path -LiteralPath $path) {
        $size = (Get-Item -LiteralPath $path).Length
        Add-Result ("binary:{0}" -f $staged) $true ("present ({0} bytes), installs as {1}" -f $size, $installed)
    }
    else {
        Add-Result ("binary:{0}" -f $staged) $false ("expected-not-built: {0} missing (installs as {1})" -f $staged, $installed)
    }
}

# --- MANIFEST.txt artifact records (name size sha256) ------------------
if ($manifestExists) {
    $records = 0
    $mismatch = $false
    foreach ($line in Get-Content -LiteralPath $manifestPath) {
        if ($line -match '^(\S+)\s+(\d+)\s+([0-9A-Fa-f]{64})\s*$') {
            $records += 1
            $name = $Matches[1]
            $size = [long] $Matches[2]
            $sha = $Matches[3]
            $path = Join-Path $Dist $name
            if (-not (Test-Path -LiteralPath $path)) {
                Add-Result ("record:{0}" -f $name) $false 'recorded in MANIFEST.txt but missing from dist\'
                $mismatch = $true
                continue
            }
            $actualSize = (Get-Item -LiteralPath $path).Length
            $actualSha = Get-FileSha256 $path
            if ($actualSize -eq $size -and $actualSha -ieq $sha) {
                Add-Result ("record:{0}" -f $name) $true ("size and sha256 match ({0} bytes)" -f $actualSize)
            }
            else {
                Add-Result ("record:{0}" -f $name) $false ("mismatch: manifest {1} {2}, on disk {3} {4}" -f $name, $size, $sha, $actualSize, $actualSha)
                $mismatch = $true
            }
        }
    }
    if ($records -eq 0) {
        Add-Result 'record:manifest' $false 'no artifact records (name size sha256) found in MANIFEST.txt'
        $mismatch = $true
    }
    if (-not $mismatch -and $records -gt 0) {
        Add-Result 'record:manifest' $true ("{0} artifact records verified" -f $records)
    }
}

# --- MSI file name ------------------------------------------------------
$msiName = 'gearport-{0}-windows-x86_64.msi' -f $Version
$msiPath = Join-Path $Dist $msiName
if (Test-Path -LiteralPath $msiPath) {
    Add-Result 'msi' $true ("{0} present" -f $msiName)
}
else {
    $others = @(Get-ChildItem -LiteralPath $Dist -Filter 'gearport-*.msi' -File |
        ForEach-Object { $_.Name })
    $hint = ''
    if ($others.Count -gt 0) {
        $hint = '; dist\ contains: ' + ($others -join ', ')
    }
    Add-Result 'msi' $false ("expected-not-built: {0} missing{1}" -f $msiName, $hint)
}

# --- SHA256SUMS ----------------------------------------------------------
$sumsPath = Join-Path $Dist 'SHA256SUMS'
if (-not (Test-Path -LiteralPath $sumsPath)) {
    Add-Result 'sha256sums' $false 'SHA256SUMS missing (the auto-updater verifies its download against it)'
}
else {
    $msiListed = $false
    $allOk = $true
    $lines = 0
    foreach ($line in Get-Content -LiteralPath $sumsPath) {
        if ($line -notmatch '^\s*([0-9A-Fa-f]{64})\s+(.+?)\s*$') { continue }
        $lines += 1
        $sha = $Matches[1]
        $name = $Matches[2]
        $path = Join-Path $Dist $name
        if (-not (Test-Path -LiteralPath $path)) {
            Add-Result ("sums:{0}" -f $name) $false 'listed in SHA256SUMS but missing from dist\'
            $allOk = $false
            continue
        }
        $actualSha = Get-FileSha256 $path
        if ($actualSha -ieq $sha) {
            Add-Result ("sums:{0}" -f $name) $true 'hash matches'
            if ($name -ieq $msiName) { $msiListed = $true }
        }
        else {
            Add-Result ("sums:{0}" -f $name) $false ("hash mismatch: listed {0}, on disk {1}" -f $sha, $actualSha)
            $allOk = $false
        }
    }
    if ($lines -eq 0) {
        Add-Result 'sha256sums' $false 'no "<sha256>  <file>" lines found in SHA256SUMS'
        $allOk = $false
    }
    elseif (-not $msiListed) {
        Add-Result 'sha256sums' $false ("{0} is not listed; the MSI is what the auto-updater verifies" -f $msiName)
        $allOk = $false
    }
    if ($allOk) {
        Add-Result 'sha256sums' $true ("all {0} listed files match dist\" -f $lines)
    }
}

if ($script:Failed -eq 0) {
    Finish 0
}
else {
    Finish 1
}