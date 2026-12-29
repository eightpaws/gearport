# perf-smoke.ps1 - замер старта, working set и CPU для Gearport.
#
# Запускает бинарники с GEARPORT_PERF=1, ждёт маркеры в логах, снимает
# память/CPU и печатает CSV + таблицу маркеров.
#
# Usage:
#   .\scripts\perf-smoke.ps1 [-DesktopExe <path>] [-AgentExe <path>]
#       [-IdleSeconds <int>]
#
# Env: GEARPORT_PERF=1 ставится автоматически; PERF_LOG_DIR переопределяет
# каталог логов (по умолчанию %TEMP%).
[CmdletBinding()]
param(
    [string]$DesktopExe = "target/release/openlogi-desktop.exe",
    [string]$AgentExe = "target/release/openlogi-agent.exe",
    [int]$IdleSeconds = 60
)

$ErrorActionPreference = "Stop"
$env:GEARPORT_PERF = "1"
$LogDir = if ($env:PERF_LOG_DIR) { $env:PERF_LOG_DIR } else { $env:TEMP }

function Get-PerfLogPath {
    param([string]$Name)
    Join-Path $LogDir "gearport-perf-$Name.log"
}

# Каждый маркер пишется один раз; читаем первое вхождение.
function Get-Markers {
    param([string]$Name)
    $path = Get-PerfLogPath $Name
    $markers = [ordered]@{}
    if (-not (Test-Path $path)) { return $markers }
    foreach ($line in Get-Content $path) {
        $parts = $line -split ' ', 2
        if ($parts.Count -eq 2 -and -not $markers.Contains($parts[0])) {
            $markers[$parts[0]] = [int]$parts[1]
        }
    }
    $markers
}

function Get-ProcessStats {
    param([string]$ProcName)
    $p = Get-Process -Name $ProcName -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $p) { return $null }
    [pscustomobject]@{
        working_set_bytes = $p.WorkingSet64
        private_bytes = $p.PrivateMemorySize64
        cpu_seconds = $p.CPU
    }
}

function Wait-ForMarker {
    param([string]$Name, [string]$Marker, [int]$TimeoutSeconds = 30)
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    $path = Get-PerfLogPath $Name
    while ((Get-Date) -lt $deadline) {
        if ((Test-Path $path) -and (Select-String -Path $path -Pattern "^$Marker " -Quiet)) {
            return $true
        }
        Start-Sleep -Milliseconds 250
    }
    $false
}

# -- очистка старых маркеров -------------------------------------------------
foreach ($name in @("desktop", "agent")) {
    $log = Get-PerfLogPath $name
    Remove-Item $log -ErrorAction SilentlyContinue
    if (Test-Path $log) { "Warning: $log не удалён" }
}

# -- запуск -------------------------------------------------------------------
$agent = Start-Process -FilePath $AgentExe -PassThru
Start-Sleep -Seconds 2
$desktop = Start-Process -FilePath $DesktopExe -PassThru

$firstFrame = Wait-ForMarker -Name "desktop" -Marker "first_frame"
$agentUp = Wait-ForMarker -Name "agent" -Marker "lifecycle_start"

# -- простой: один снимок в секунду -------------------------------------------
$idle = @()
for ($i = 0; $i -lt $IdleSeconds; $i++) {
    Start-Sleep -Seconds 1
    $idle += [pscustomobject]@{
        sample = "idle_$i"
        desktop_working_set_bytes = (Get-ProcessStats "openlogi-desktop").working_set_bytes
        desktop_private_bytes = (Get-ProcessStats "openlogi-desktop").private_bytes
        desktop_cpu_seconds = (Get-ProcessStats "openlogi-desktop").cpu_seconds
        agent_working_set_bytes = (Get-ProcessStats "openlogi-agent").working_set_bytes
        agent_private_bytes = (Get-ProcessStats "openlogi-agent").private_bytes
        agent_cpu_seconds = (Get-ProcessStats "openlogi-agent").cpu_seconds
    }
}

# -- итог ----------------------------------------------------------------------
$desktopStats = Get-ProcessStats "openlogi-desktop"
$agentStats = Get-ProcessStats "openlogi-agent"
$rows = @()
if ($desktopStats) {
    $rows += [pscustomobject]@{ sample = "desktop_final" } + $desktopStats
}
if ($agentStats) {
    $rows += [pscustomobject]@{ sample = "agent_final" } + $agentStats
}
$rows += $idle

""
"## Маркеры (мс от начала процесса)"
$desktopMarkers = Get-Markers "desktop"
$agentMarkers = Get-Markers "agent"
foreach ($k in $desktopMarkers.Keys) { "desktop`t$k`t$($desktopMarkers[$k])" }
foreach ($k in $agentMarkers.Keys) { "agent`t$k`t$($agentMarkers[$k])" }
""
"## Продолжительность жизни замеров"
"desktop_alive=$(-not $desktop.HasExited) first_frame_seen=$firstFrame agent_alive=$(-not $agent.HasExited) lifecycle_seen=$agentUp"

$csv = "perf-smoke-results.csv"
$rows | Export-Csv -NoTypeInformation -Path $csv
""
"Wrote: $((Resolve-Path $csv).Path)"