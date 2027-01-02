#requires -Version 5.1
<#
  check-wxs-0.1.5.ps1 - валидация packaging/windows/Gearport.wxs для 0.1.5.

  Проверяет, что MSI-пакет ставит правильные имена exe, ярлык ведёт на
  установленный GUI, MajorUpgrade разрешает понижение версий без
  мусора, а UpgradeCode не менялся (иначе старые установки не обновятся).

  Печатает строки PASS/FAIL, при любом FAIL возвращает exit 1.

  Запуск:
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\check-wxs-0.1.5.ps1
  Опция -WxsPath указывает другой .wxs (по умолчанию файл рядом с репозиторием).
#>
[CmdletBinding()]
param(
    [string]$WxsPath = ''
)

$ErrorActionPreference = 'Stop'
$script:failed = $false

# $PSScriptRoot в дефолтах param() на Windows PowerShell 5.1 пуст,
# поэтому путь вычисляем в теле скрипта.
if (-not $WxsPath) {
    $repoRoot = Split-Path $PSScriptRoot -Parent
    $WxsPath = Join-Path $repoRoot 'packaging\windows\Gearport.wxs'
}

function Report($ok, $line) {
    if ($ok) {
        Write-Host "PASS $line"
    } else {
        $script:failed = $true
        Write-Host "FAIL $line"
    }
}

if (-not (Test-Path -LiteralPath $WxsPath)) {
    Write-Host "FAIL WXS not found: $WxsPath"
    exit 1
}

Write-Host "WXS: $WxsPath"

# <?if ... ?> и <?define ... ?> - это XML processing instructions,
# XmlDocument парсит их без ошибок.
$doc = New-Object System.Xml.XmlDocument
$doc.Load((Resolve-Path -LiteralPath $WxsPath).Path)

$ns = New-Object System.Xml.XmlNamespaceManager($doc.NameTable)
$ns.AddNamespace('w', 'http://wixtoolset.org/schemas/v4/wxs')

# 1. MainExecutable: ставится как Gearport.exe, источник - $(var.ExeFile)
#    (подписанный билд gearport-desktop.exe; CI подставляет путь через -d ExeFile).
$mainFile = $doc.SelectSingleNode('//w:Component[@Id="MainExecutable"]/w:File', $ns)
Report ($null -ne $mainFile) 'MainExecutable component exists'
if ($null -ne $mainFile) {
    Report ($mainFile.GetAttribute('Name') -eq 'Gearport.exe') "MainExecutable Name=Gearport.exe (actual: '$($mainFile.GetAttribute('Name'))')"
    Report ($mainFile.GetAttribute('Source') -eq '$(var.ExeFile)') "MainExecutable Source=`$(var.ExeFile) -> gearport-desktop.exe (actual: '$($mainFile.GetAttribute('Source'))')"
}

# 2. Agent и overlay: собственные имена в пакете.
$agentFile = $doc.SelectSingleNode('//w:Component[@Id="AgentExecutable"]/w:File', $ns)
Report ($null -ne $agentFile -and $agentFile.GetAttribute('Name') -eq 'gearport-agent.exe') "AgentExecutable Name=gearport-agent.exe (actual: '$($agentFile.GetAttribute('Name'))')"
$overlayFile = $doc.SelectSingleNode('//w:Component[@Id="OverlayExecutable"]/w:File', $ns)
Report ($null -ne $overlayFile -and $overlayFile.GetAttribute('Name') -eq 'gearport-overlay.exe') "OverlayExecutable Name=gearport-overlay.exe (actual: '$($overlayFile.GetAttribute('Name'))')"

# 3. Ярлык Пуска ведёт на установленный GUI.
$shortcut = $doc.SelectSingleNode('//w:Shortcut[@Target="[INSTALLFOLDER]Gearport.exe"]', $ns)
Report ($null -ne $shortcut) 'Shortcut Target=[INSTALLFOLDER]Gearport.exe'

# 4. MajorUpgrade: одно направление понижения, без конфликтующих атрибутов.
$major = $doc.SelectSingleNode('//w:Package/w:MajorUpgrade', $ns)
Report ($null -ne $major) 'MajorUpgrade exists'
if ($null -ne $major) {
    Report ($major.GetAttribute('AllowDowngrades') -eq 'yes') 'MajorUpgrade AllowDowngrades=yes'
    Report ($major.GetAttribute('AllowSameVersionUpgrades') -eq '') 'MajorUpgrade has no AllowSameVersionUpgrades'
    Report ($major.GetAttribute('DowngradeErrorMessage') -eq '') 'MajorUpgrade has no DowngradeErrorMessage'
}

# 5. UpgradeCode не менялся: один на x64 и один на arm64, фиксированы
#    навсегда (WindowsInstaller считает обе архитектуры 64-битными).
$raw = Get-Content -LiteralPath $WxsPath -Raw -Encoding UTF8
Report ($raw.Contains('981D0C70-179E-4EE8-8F1E-0EB6877EAE94')) 'UpgradeCode x64 unchanged: 981D0C70-179E-4EE8-8F1E-0EB6877EAE94'
Report ($raw.Contains('2A989A66-36FE-4999-ACE2-3E79AE02D12A')) 'UpgradeCode arm64 unchanged: 2A989A66-36FE-4999-ACE2-3E79AE02D12A'

# 6. GUI ставится ровно одним файлом с именем Gearport.exe. Имя установленного
#    файла живёт на File/@Name (не на Component), поэтому запрашиваем именно
#    //w:File и требуем единственное вхождение - дубль имени сломал бы
#    установку, а пустой результат означает, что GUI потерялся из пакета.
$guiFiles = $doc.SelectNodes('//w:File[@Name="Gearport.exe"]', $ns)
$guiCount = $guiFiles.Count
Report ($guiCount -eq 1) ('Exactly one File Name="Gearport.exe" (actual: ' + $guiCount + ')')

if ($script:failed) {
    Write-Host 'RESULT: FAIL'
    exit 1
}
Write-Host 'RESULT: PASS'
exit 0
