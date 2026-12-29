<#
.SYNOPSIS
    guard-vm-check.ps1 - read-only дамп и сравнение ключей реестра
    политики блокировки автоустановки (Gearport guard).

.DESCRIPTION
    Сценарий проверки на чистой Windows VM
    (docs/reports/0.3-guard-vm-scenario.md).

    Режимы:
      dump    - снятие снимка: несколько ключей реестра политики
                (спека vendor-autoinstall-block.md §3-§5) +
                наблюдения (службы/устройства Logitech, ключи
                автозапуска). ТОЛЬКО ЧТЕНИЕ реестра: ни один ключ
                не создаётся и не изменяется; файл пишется только в
                -Out.
      compare - сравнение двух снимков: попарно (key, name) ->
                значение; печатает таблицу расхождений по ключам
                политики и по наблюдениям. Exit 0 - ключи политики
                совпали, 1 - есть расхождения, 2 - ошибка.

    Ключи политики зеркалят `gearport-guard::policy::default_policy`
    (crates/gearport-guard/src/policy.rs): если политика изменится,
    список ниже нужно обновить синхронно.

.EXAMPLE
    .\guard-vm-check.ps1 -Mode dump -Out .\guard-pre.json
    .\guard-vm-check.ps1 -Mode compare -Before .\guard-pre.json -After .\guard-post.json

.NOTES
    Скрипт никуда не пишет, кроме -Out (JSON-дамп); в реестр не
    пишет и не создаёт ключей. Запись - единственный допуск
    `gearport guard apply --confirm`, и он вне этого скрипта.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateSet('dump', 'compare')]
    [string] $Mode,

    [string] $Out,

    [string] $Before,

    [string] $After
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# ---------------------------------------------------------------------------
# Ключи политики (зеркало crank default_policy). Путь - без префикса
# HKLM\ (корень задан явно). Значения - всегда REG_DWORD 1.
# ---------------------------------------------------------------------------
$GuardKeys = @(
    [pscustomobject]@{ Path = 'SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate'
                      Name = 'ExcludeWUDriversInQualityUpdate' },
    [pscustomobject]@{ Path = 'SOFTWARE\Policies\Microsoft\Windows\Device Metadata'
                      Name = 'PreventDeviceMetadataFromNetwork' },
    [pscustomobject]@{ Path = 'SOFTWARE\Policies\Microsoft\Windows\DeviceInstall\Restrictions'
                      Name = 'DenyDeviceIDsRetroactive' },
    [pscustomobject]@{ Path = 'SOFTWARE\Policies\Microsoft\Windows\DeviceInstall\Restrictions'
                      Name = 'DenyDeviceIDs' }
)
$DenySubKey = 'SOFTWARE\Policies\Microsoft\Windows\DeviceInstall\Restrictions\DenyDeviceIDs'

function Read-RegDword {
    <# READ-ONLY: OpenSubKey(..., false) не создаёт ключ. Политика -
       машинный контекст (HKLM), HKCU не просматривается.
       Отсутствующий ключ/значение -> $null (не ошибка). #>
    param([string]$Path, [string]$Name)
    $key = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey($Path, $false)
    if ($null -eq $key) { return $null }
    try {
        $value = $key.GetValue($Name, $null,
            [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        if ($null -ne $value) { return [Convert]::ToUInt32($value, 10) }
    } finally { $key.Close() }
    return $null
}

function Get-RegistrySnapshot {
    $keys = @()
    foreach ($k in $GuardKeys) {
        $keys += [pscustomobject]@{
            key   = 'HKLM\' + $k.Path
            name  = $k.Name
            value = Read-RegDword -Path $k.Path -Name $k.Name
        }
    }
    # Подключи DenyDeviceIDs\<HWID> - каждый HWID отдельным значением.
    $denyValues = @()
    $sub = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey($DenySubKey, $false)
    if ($null -ne $sub) {
        try {
            foreach ($vn in $sub.GetValueNames()) {
                $denyValues += [pscustomobject]@{
                    key   = 'HKLM\' + $DenySubKey
                    name  = $vn
                    value = [Convert]::ToUInt32($sub.GetValue($vn), 10)
                }
            }
        } finally { $sub.Close() }
    }

    # Наблюдения (тоже только чтение): службы, автозапуск, PnP.
    $services = @(Get-Service |
        Where-Object { $_.Name -match '^(LGHUB|Logi|OptionsPlus)' } |
        ForEach-Object { [pscustomobject]@{ name = $_.Name; status = [string]$_.Status } })

    $runKeys = @()
    foreach ($hive in @('LocalMachine', 'CurrentUser')) {
        $p = 'SOFTWARE\Microsoft\Windows\CurrentVersion\Run'
        $k = [Microsoft.Win32.Registry]::$hive.OpenSubKey($p, $false)
        if ($null -ne $k) {
            try {
                foreach ($vn in $k.GetValueNames()) {
                    if ($vn -match 'logi') {
                        $runKeys += [pscustomobject]@{
                            hive    = $hive
                            name    = $vn
                            command = [string]$k.GetValue($vn)
                        }
                    }
                }
            } finally { $k.Close() }
        }
    }

    $pnp = @()
    try {
        $pnp = @(Get-PnpDevice |
            Where-Object { $_.InstanceId -like '*VID_046D*' } |
            ForEach-Object { [pscustomobject]@{
                instanceId = $_.InstanceId
                status     = [string]$_.Status
                friendly   = [string]$_.FriendlyName
            } })
    } catch {
        $pnp = @()  # PnP недоступен - не повод валить дамп.
    }

    [pscustomobject]@{
        version      = 1
        taken_utc    = (Get-Date).ToUniversalTime().ToString('o')
        machine      = [Environment]::MachineName
        user         = [Environment]::UserName
        keys         = $keys
        deny_values  = $denyValues
        observations = [pscustomobject]@{
            services      = $services
            logi_run_keys = $runKeys
            pnp_logitech  = $pnp
        }
    }
}

function Write-Snapshot {
    param($Snapshot, [string]$Path)
    $dir = Split-Path -Parent $Path
    if ($dir -and -not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir | Out-Null }
    $Snapshot | ConvertTo-Json -Depth 6 | Set-Content -Path $Path -Encoding UTF8
    Write-Host "дамп записан: $Path"
}

function Compare-Snapshots {
    param($Before, $After)

    $rows = @()
    $indexBefore = @{}
    foreach ($e in $Before.keys) { $indexBefore[$e.key + '|' + $e.name] = $e.value }
    $seen = @{}
    foreach ($e in $Before.keys) {
        $seen[$e.key + '|' + $e.name] = $true
        $b = $indexBefore[$e.key + '|' + $e.name]
        $a = ($After.keys | Where-Object { "$($_.key)|$($_.name)" -eq ($e.key + '|' + $e.name) }).value
        $verdict = if ($b -eq $a) { 'совпадает' }
                   elseif ($null -eq $b) { 'Добавлено' }
                   elseif ($null -eq $a) { 'Удалено' }
                   else { 'Изменено' }
        $rows += [pscustomobject]@{
            Класс = 'ключ политики'
            Path  = $e.key
            Name  = $e.name
            Before = if ($null -eq $b) { '-' } else { $b }
            After  = if ($null -eq $a) { '-' } else { $a }
            Verdict = $verdict
        }
    }
    # Значения, появившиеся только в After (ключи вне списка $GuardKeys).
    foreach ($e in $After.keys) {
        $id = $e.key + '|' + $e.name
        if (-not $seen.ContainsKey($id)) {
            $rows += [pscustomobject]@{
                Класс = 'ключ политики (только после)'
                Path  = $e.key; Name = $e.name
                Before = '-'; After = $(if ($null -eq $e.value) { '-' } else { $e.value })
                Verdict = 'Добавлено'
            }
        }
    }

    # Наблюдения - справочно, на вердикт не влияют.
    $obsDiff = @()
    foreach ($section in @('services', 'logi_run_keys', 'pnp_logitech')) {
        $b = $Before.observations.$section
        $a = $After.observations.$section
        $bj = ($b | ForEach-Object { $_ | ConvertTo-Json -Compress }) -join "`n"
        $aj = ($a | ForEach-Object { $_ | ConvertTo-Json -Compress }) -join "`n"
        if ($bj -ne $aj) {
            $obsDiff += [pscustomobject]@{
                Класс = "наблюдение: $section"
                Path  = '-'
                Name  = '-'
                Before = $(if ($bj) { $bj } else { '-' })
                After  = $(if ($aj) { $aj } else { '-' })
                Verdict = 'отличается (справочно)'
            }
        }
    }

    $all = @($rows) + @($obsDiff)
    $all | Format-Table -AutoSize -Wrap | Out-String | Write-Host

    # Вердикт: только по ключам политики.
    $policy = @($rows | Where-Object { $_.Verdict -ne 'совпадает' })
    if ($policy.Count -eq 0) {
        Write-Host 'ИТОГ: ключи политики совпадают (exit 0).'
        return 0
    }
    Write-Host "ИТОГ: расхождения по ключам политики: $($policy.Count) (exit 1)."
    return 1
}

# ---------------------------------------------------------------------------
switch ($Mode) {
    'dump' {
        if (-not $Out) { $Out = Join-Path $env:TEMP 'guard-vm-dump.json' }
        Write-Snapshot -Snapshot (Get-RegistrySnapshot) -Path $Out
        exit 0
    }
    'compare' {
        if (-not $Before -or -not $After) {
            [Console]::Error.WriteLine("ошибка: compare требует -Before и -After (пути к JSON-дампу).")
            exit 2
        }
        try {
            $snapBefore = Get-Content -Raw -Path $Before | ConvertFrom-Json
            $snapAfter  = Get-Content -Raw -Path $After  | ConvertFrom-Json
        } catch {
            [Console]::Error.WriteLine("ошибка: не удалось прочитать дамп: $($_.Exception.Message)")
            exit 2
        }
        exit (Compare-Snapshots -Before $snapBefore -After $snapAfter)
    }
}