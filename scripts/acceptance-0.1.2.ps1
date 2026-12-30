<#
.SYNOPSIS
    acceptance-0.1.2.ps1 - приёмка установленной версии Gearport 0.1.x.

.DESCRIPTION
    Проверяет установленный пакет и запущенное приложение на ПК
    владельца и печатает чек-лист pass/fail:

      1. каталог установки %LOCALAPPDATA%\Programs\Gearport на месте;
      2. версия CLI: `gearport.exe --version` содержит ожидаемую
         версию по умолчанию (0.1.2, переопределяется -Version);
      3. до теста не запущен ни один процесс приложения
         (Gearport/Gearport, gearport-desktop, gearport-agent,
         gearport-overlay) - старый инстанс надо закрыть;
      4. запуск приложения с GEARPORT_PERF=1 и доживание до
         маркера `first_frame` в %TEMP%\gearport-perf-desktop.log;
      5. замеры: working set, private bytes и CPU процесса;
         бюджеты: first_frame <= 3000 мс, RAM <= 150 МБ,
         CPU в простое <= 1% (переопределяются параметрами);
      6. тестовый инстанс завершается скриптом сам, и после
         этого не остаётся процессов приложения.

    Замеры дублируют логику scripts/perf-smoke.ps1 (маркеры
    `gearport-perf-<process>.log`, Get-Process, тот же формат
    вывода), но привязаны к установленному приложению. Если
    заданы -ReleaseDesktopExe и -ReleaseAgentExe, скрипт
    дополнительно вызывает perf-smoke.ps1 на этих бинарниках.

    Скрипт ничего не переписывает и не настраивает: только
    чтение, запуск и остановка тестового инстанса.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts\acceptance-0.1.2.ps1

.EXAMPLE
    # приёмка другой версии или другие бюджеты
    .\scripts\acceptance-0.1.2.ps1 -Version 0.1.2 -IdleSeconds 30

.NOTES
    Exit 0 - все проверки прошли; 1 - есть FAIL; 2 - ошибка среды
    (папки установки нет, бинарника нет, запуск не удался).
    Результаты можно сохранить в markdown: -OutFile путь.
#>
[CmdletBinding()]
param(
    [string] $Version = "0.1.2",
    [string] $InstallDir = (Join-Path $env:LOCALAPPDATA "Programs\Gearport"),
    [int] $StartBudgetMs = 3000,
    [int] $RamBudgetMB = 150,
    [double] $CpuIdleBudgetPct = 1.0,
    [int] $IdleSeconds = 20,
    [int] $LaunchTimeoutSeconds = 30,
    [string] $ReleaseDesktopExe,
    [string] $ReleaseAgentExe,
    [switch] $SkipLaunch,
    [string] $OutFile
)

$ErrorActionPreference = 'Stop'
$scriptDir = $PSScriptRoot
$repoRoot = Split-Path $scriptDir -Parent

$results = @()
function Add-Check {
    param([string] $Name, [string] $Detail, [bool] $Ok)
    $script:results += [pscustomobject]@{
        Check  = $Name
        Result = if ($Ok) { "PASS" } else { "FAIL" }
        Detail = $Detail
    }
}

function Get-PerfLogPath([string] $Name) {
    Join-Path $env:TEMP "gearport-perf-$Name.log"
}

function Get-Markers([string] $Name) {
    $path = Get-PerfLogPath $Name
    $markers = @{}
    if (-not (Test-Path $path)) { return $markers }
    foreach ($line in Get-Content $path) {
        $parts = $line -split ' ', 2
        if ($parts.Count -eq 2 -and -not $markers.ContainsKey($parts[0])) {
            $markers[$parts[0]] = [int64] $parts[1]
        }
    }
    $markers
}

function Wait-ForMarker([string] $Name, [string] $Marker, [int] $Seconds) {
    $deadline = (Get-Date).AddSeconds($Seconds)
    $path = Get-PerfLogPath $Name
    while ((Get-Date) -lt $deadline) {
        if ((Test-Path $path) -and
            (Select-String -Path $path -Pattern "^$Marker " -Quiet)) {
            return $true
        }
        Start-Sleep -Milliseconds 250
    }
    $false
}

function Get-ProcessStat([string] $ProcName) {
    $p = Get-Process -Name $ProcName -ErrorAction SilentlyContinue |
        Select-Object -First 1
    if (-not $p) { return $null }
    [pscustomobject]@{
        name            = $p.Name
        working_set_mb  = [math]::Round($p.WorkingSet64 / 1MB, 1)
        private_mb      = [math]::Round($p.PrivateMemorySize64 / 1MB, 1)
        cpu_seconds     = $p.CPU
    }
}

function Clear-PerfLogs {
    foreach ($name in @("desktop", "agent")) {
        Remove-Item (Get-PerfLogPath $name) -ErrorAction SilentlyContinue
        if (Test-Path (Get-PerfLogPath $name)) {
            Write-Warning "Не удалось удалить $(Get-PerfLogPath $name)"
        }
    }
}

function Stop-AppProcesses {
    foreach ($name in @("Gearport", "Gearport", "gearport-desktop",
                        "gearport-agent", "gearport-overlay")) {
        Get-Process -Name $name -ErrorAction SilentlyContinue |
            Stop-Process -Force -ErrorAction SilentlyContinue
    }
}

# ---------------------------------------------------------------------------
# 1. Каталог установки.
if (-not (Test-Path $InstallDir)) {
    Write-Host "FAIL: каталог установки не найден: $InstallDir"
    Write-Host "Установите MSI 0.1.x или укажите -InstallDir."
    exit 2
}
Add-Check "каталог установки" $InstallDir $true

# 2. Exe приложения: в 0.1.x имя файла GUI - Gearport.exe вместе с
#    историей; берём первый найденный из списка и запоминаем
#    фактическое имя процесса для остальных проверок.
$desktopCandidates = @("Gearport.exe", "Gearport.exe", "gearport-desktop.exe")
$desktopExe = $null
foreach ($c in $desktopCandidates) {
    $p = Join-Path $InstallDir $c
    if (Test-Path $p) { $desktopExe = $p; break }
}
if (-not $desktopExe) {
    Write-Host "FAIL: в $InstallDir нет ни одного exe приложения"
    exit 2
}
Add-Check "exe приложения" $desktopExe $true

# 3. Версия CLI.
$cliExe = Join-Path $InstallDir "bin\gearport.exe"
if (Test-Path $cliExe) {
    $cliOut = ""
    try { $cliOut = (& $cliExe --version 2>&1 | Out-String).Trim() }
    catch { $cliOut = "ошибка запуска: $_" }
    $ok = $cliOut -match [regex]::Escape($Version)
    Add-Check "версия CLI" "$cliOut (ожидалось: $Version)" $ok
} else {
    Add-Check "версия CLI" "нет $cliExe" $false
}

# 4. Чистый старт: ни одного инстанса приложения до теста.
$stray = @()
foreach ($name in @("Gearport", "Gearport", "gearport-desktop",
                    "gearport-agent", "gearport-overlay")) {
    $p = Get-Process -Name $name -ErrorAction SilentlyContinue
    if ($p) { $stray += "$name (PID $($p.Id))" }
}
Add-Check "процессы до теста" $(if ($stray) { $stray -join ", " }
                                else { "нет запущенных инстансов" }) `
            ($stray.Count -eq 0)

if ($stray.Count -gt 0 -and -not $SkipLaunch) {
    Write-Host ""
    Write-Host "FAIL-безопасность: на ПК уже запущен инстанс приложения."
    Write-Host "Скрипт не станет останавливать его: закройте приложение"
    Write-Host "и запустите приёмку заново."
    Write-Host "Пропуск проверок запуска: -SkipLaunch"
    # Не запускаем и не убиваем чужой инстанс: печатаем итог и выходим.
    $fails = @($results | Where-Object { $_.Result -eq "FAIL" })
    Write-Host ""
    foreach ($r in $results) {
        Write-Host ("{0,-6} {1,-28} {2}" -f $r.Result, $r.Check, $r.Detail)
    }
    Write-Host ""
    Write-Host ("ИТОГ: {0} PASS, {1} FAIL" -f ($results.Count - $fails.Count),
        $fails.Count)
    exit 1
}

if ($SkipLaunch) {
    Write-Host "SkipLaunch: запуск и замеры пропущены."
} else {
    # 5. Запуск с GEARPORT_PERF=1.
    Clear-PerfLogs
    $env:GEARPORT_PERF = "1"
    $proc = Start-Process -FilePath $desktopExe -PassThru
    $desktopProcName = (Get-Process -Id $proc.Id).Name
    $firstFrame = Wait-ForMarker "desktop" "first_frame" $LaunchTimeoutSeconds
    $agentUp = Wait-ForMarker "agent" "lifecycle_start" $LaunchTimeoutSeconds

    $desktopMarkers = Get-Markers "desktop"
    $agentMarkers = Get-Markers "agent"
    Add-Check "маркер first_frame" $(if ($firstFrame) {
        "first_frame = $($desktopMarkers['first_frame']) мс"
    } else { "не появился за $($LaunchTimeoutSeconds) c" }) $firstFrame
    Add-Check "маркер lifecycle_start (агент)" $(if ($agentUp) {
        "lifecycle_start = $($agentMarkers['lifecycle_start']) мс"
    } else { "не появился за $($LaunchTimeoutSeconds) c" }) $agentUp

    # Бюджет старта.
    $ok = $desktopMarkers.ContainsKey("first_frame") -and
          $desktopMarkers["first_frame"] -le $StartBudgetMs
    Add-Check "бюджет старта <= ${StartBudgetMs} мс" $(if ($firstFrame) {
        "first_frame = $($desktopMarkers['first_frame']) мс"
    } else { "маркер не появился" }) $ok

    # 6. Простой: замеры CPU-дельты и памяти.
    $cpu0 = (Get-Process -Id $proc.Id -ErrorAction SilentlyContinue).CPU
    Start-Sleep -Seconds $IdleSeconds
    $p1 = Get-Process -Id $proc.Id -ErrorAction SilentlyContinue
    $p2 = Get-Process -Name "gearport-agent" -ErrorAction SilentlyContinue |
          Select-Object -First 1
    if ($p1) {
        $dCpu = if ($cpu0 -and $p1.CPU) { $p1.CPU - $cpu0 } else { 0 }
        $cpuPct = if ($dCpu -ge 0) {
            [math]::Round(100 * $dCpu / $IdleSeconds, 2)
        } else { 0 }
        Add-Check "CPU в простое <= ${CpuIdleBudgetPct}%" `
            "дельта = $([math]::Round($dCpu,2)) c за $IdleSeconds c" `
            ($cpuPct -le $CpuIdleBudgetPct)
        Add-Check "RAM (working set) <= ${RamBudgetMB} МБ" `
            "desktop = $($p1.WorkingSet64 / 1MB) МБ" `
            ($p1.WorkingSet64 / 1MB -le $RamBudgetMB)
        Write-Host ""
        Write-Host "## Замеры (после $IdleSeconds c простоя)"
        $stat = Get-ProcessStat $desktopProcName
        if ($stat) {
            Write-Host ("desktop`t$($stat.working_set_mb) МБ`t" +
                "private $($stat.private_mb) МБ`tCPU $($stat.cpu_seconds) c")
        }
        $agentStat = Get-ProcessStat "gearport-agent"
        if ($agentStat) {
            Write-Host ("agent`t$($agentStat.working_set_mb) МБ`t" +
                "private $($agentStat.private_mb) МБ`t" +
                "CPU $($agentStat.cpu_seconds) c")
        }
        Write-Host ""
    } else {
        Add-Check "замеры" "процесс $desktopProcName завершился раньше" $false
    }

    # 7. Остановка тестового инстанса: после теста процессов
    #    приложения остаться не должно.
    Stop-AppProcesses
    Start-Sleep -Seconds 2
    $leftover = @()
    foreach ($name in @("Gearport", "Gearport", "gearport-desktop",
                        "gearport-agent", "gearport-overlay")) {
        $p = Get-Process -Name $name -ErrorAction SilentlyContinue
        if ($p) { $leftover += "$name (PID $($p.Id))" }
    }
    Add-Check "процессы после теста" $(if ($leftover) {
        $leftover -join ", "
    } else { "все остановлены" }) ($leftover.Count -eq 0)
}

# 8. Необязательное: переиспользование perf-smoke на релизных
#    бинарниках, если заданы.
if ($ReleaseDesktopExe -and $ReleaseAgentExe) {
    $smoke = Join-Path $scriptDir "perf-smoke.ps1"
    if (Test-Path $smoke) {
        Write-Host ""
        Write-Host "## perf-smoke.ps1 ($ReleaseDesktopExe)"
        & $smoke -DesktopExe $ReleaseDesktopExe -AgentExe $ReleaseAgentExe `
                 -IdleSeconds $IdleSeconds
    } else {
        Write-Warning "perf-smoke.ps1 не найден: $smoke"
    }
}

# ---------------------------------------------------------------------------
# Итог.
Write-Host ""
Write-Host "## Чек-лист приёмки 0.1.x"
foreach ($r in $results) {
    Write-Host ("{0,-6} {1,-28} {2}" -f $r.Result, $r.Check, $r.Detail)
}
$fails = @($results | Where-Object { $_.Result -eq "FAIL" })
Write-Host ""
Write-Host ("ИТОГ: {0} PASS, {1} FAIL" -f ($results.Count - $fails.Count),
    $fails.Count)
if ($OutFile) {
    $lines = @("# Чек-лист приёмки 0.1.x") +
        ($results | ForEach-Object {
            "- $($_.Result) `$($_.Check)`: $($_.Detail)"
        })
    Set-Content -LiteralPath $OutFile -Value $lines -Encoding UTF8
    Write-Host "Записано: $((Resolve-Path $OutFile).Path)"
}

if ($fails.Count -gt 0) { exit 1 }
exit 0