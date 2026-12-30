# capture-ui.ps1 - запустить собранный gearport-desktop.exe, дождаться главного
# окна, закрыть модальные first-run диалоги (Escape = "Не сейчас" для окна
# согласия на проверку обновлений), снять скриншот главного окна через
# System.Drawing CopyFromScreen в docs/reports/ui-0.1-main.png и завершить
# процесс (включая запущенный им агент).
#
# Использование:
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\capture-ui.ps1
#   [-Exe <путь к exe>]  - переопределить бинарник (по умолчанию
#                          target\release\gearport-desktop.exe, затем dist\)
#   [-Out <путь к png>]  - по умолчанию docs\reports\ui-0.1-main.png
#   [-TimeoutSec <n>]    - сколько секунд ждать появления окна (по умолчанию 60)
#
# Коды возврата: 0 - окно найдено и png записан (не пустой), 1 - ошибка.

[CmdletBinding()]
param(
    [string]$Exe,
    [string]$Out,
    [int]$TimeoutSec = 60
)

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot

# --- разрешение бинарника и пути вывода ---------------------------------------
if (-not $Exe) {
    $candidates = @(
        (Join-Path $repoRoot 'target\release\gearport-desktop.exe'),
        (Join-Path $repoRoot 'dist\gearport-desktop.exe')
    )
    $Exe = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $Exe) { throw 'gearport-desktop.exe не найден в target\release и dist; собери через D:\work\gearport\cargo-msvc.cmd' }
}
$Exe = (Resolve-Path $Exe).Path
if (-not $Out) { $Out = Join-Path $repoRoot 'docs\reports\ui-0.1-main.png' }
$OutDir = Split-Path -Parent $Out
if (-not (Test-Path $OutDir)) { New-Item -ItemType Directory -Path $OutDir | Out-Null }

Write-Host "exe : $Exe"
Write-Host "png : $Out"

# --- P/Invoke -----------------------------------------------------------------
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms

$src = @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class Win {
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc cb, IntPtr lParam);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll")] public static extern int GetWindowTextLength(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern int GetWindowText(IntPtr hWnd, StringBuilder text, int maxCount);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint idAttach, uint idAttachTo, bool fAttach);
    [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hWnd, out RECT r);
    [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr hwnd, int attr, out RECT r, int size);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
}
'@
Add-Type -TypeDefinition $src

function Find-ProcessWindows([uint32]$Pid_) {
    $list = New-Object System.Collections.ArrayList
    $cb = [Win+EnumWindowsProc] {
        param($hWnd, $lParam)
        $procId = 0
        [void][Win]::GetWindowThreadProcessId($hWnd, [ref]$procId)
        if ($procId -eq $Pid_) {
            $len = [Win]::GetWindowTextLength($hWnd)
            if ($len -gt 0) {
                $sb = New-Object System.Text.StringBuilder ($len + 1)
                [void][Win]::GetWindowText($hWnd, $sb, $sb.Capacity)
                [void]$list.Add([pscustomobject]@{
                    Handle  = $hWnd
                    Title   = $sb.ToString()
                    Visible = [Win]::IsWindowVisible($hWnd)
                })
            }
        }
        return $true
    }
    [void][Win]::EnumWindows($cb, [IntPtr]::Zero)
    return @($list)
}

function Window-Area($w) {
    $r = New-Object Win+RECT
    [void][Win]::DwmGetWindowAttribute($w.Handle, 9, [ref]$r, [Runtime.InteropServices.Marshal]::SizeOf($r))
    return ($r.Right - $r.Left) * ($r.Bottom - $r.Top)
}

# --- запуск --------------------------------------------------------------------
$prev = Get-Process -Name 'gearport-desktop' -ErrorAction SilentlyContinue
if ($prev) {
    Write-Warning "уже запущенный gearport-desktop найден (PID $($prev.Id -join ', ')); прекращаю, чтобы не мешать single-instance"
    exit 1
}

$proc = Start-Process -FilePath $Exe -WorkingDirectory (Split-Path -Parent $Exe) -PassThru
Write-Host "запущен PID $($proc.Id)"

# --- ожидание первого окна -------------------------------------------------------
$deadline = (Get-Date).AddSeconds($TimeoutSec)
while ((Get-Date) -lt $deadline) {
    Start-Sleep -Milliseconds 500
    if ($proc.HasExited) {
        Write-Host "процесс завершился с кодом $($proc.ExitCode) до появления окна"
        exit 1
    }
    $wins = @(Find-ProcessWindows $proc.Id | Where-Object { $_.Visible })
    if ($wins.Count -gt 0) { break }
}
if (-not $wins -or $wins.Count -eq 0) {
    Write-Host "окно не появилось за $TimeoutSec c; завершаю процесс"
    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
    exit 1
}

#_daем стартовым диалогам (согласие на проверку обновлений) открыться
Start-Sleep -Seconds 2
$wins = @(Find-ProcessWindows $proc.Id | Where-Object { $_.Visible })

# --- закрыть модальные first-run диалоги (Escape = ответ "Не сейчас") -------------
for ($i = 0; $i -lt 4; $i++) {
    $wins = @(Find-ProcessWindows $proc.Id | Where-Object { $_.Visible })
    if ($wins.Count -le 1) { break }
    # диалог - самое маленькое окно; главное - самое большое
    $ordered = @($wins | Sort-Object { Window-Area $_ })
    $dialog = $ordered[0]
    Write-Host "закрываю модальный диалог '$($dialog.Title)' (Escape)"
    try {
        $ws = New-Object -ComObject WScript.Shell
        [void]$ws.AppActivate($dialog.Handle)
        Start-Sleep -Milliseconds 300
        $ws.SendKeys('{ESC}')
    } catch {
        Write-Warning "не удалось отправить Escape: $_"
    }
    Start-Sleep -Milliseconds 800
}

# --- main window = самое большое видимое окно -------------------------------------
$wins = @(Find-ProcessWindows $proc.Id | Where-Object { $_.Visible })
if ($wins.Count -eq 0) {
    Write-Host 'видимых окон не осталось - главное окно не появилось'
    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
    exit 1
}
$win = @($wins | Sort-Object { Window-Area $_ } -Descending)[0]
Write-Host "главное окно: '$($win.Title)' (hwnd $($win.Handle))"

# --- вывод вперёд и захват --------------------------------------------------------
[void][Win]::ShowWindow($win.Handle, 9)  # SW_RESTORE
# AttachThreadInput обходит foreground-lock фонового процесса: иначе окно
# остаётся под чужим (например, браузером) и CopyFromScreen снимает его.
$fg = [Win]::GetForegroundWindow()
$fgPid = [uint32]0
$fgThread = [Win]::GetWindowThreadProcessId($fg, [ref]$fgPid)
$tgtPid = [uint32]0
$tgtThread = [Win]::GetWindowThreadProcessId($win.Handle, [ref]$tgtPid)
$myThread = [Win]::GetCurrentThreadId()
[void][Win]::AttachThreadInput($myThread, $fgThread, $true)
[void][Win]::AttachThreadInput($myThread, $tgtThread, $true)
[void][Win]::BringWindowToTop($win.Handle)
[void][Win]::SetForegroundWindow($win.Handle)
[void][Win]::AttachThreadInput($myThread, $fgThread, $false)
[void][Win]::AttachThreadInput($myThread, $tgtThread, $false)
Start-Sleep -Milliseconds 1200

$rect = New-Object Win+RECT
$ok = [Win]::GetClientRect($win.Handle, [ref]$rect)
if (-not $ok) { throw 'GetClientRect не сработал' }
# клиентская область + рамка: берём DWM-рамку вокруг клиентского размера
$origin = New-Object Win+RECT
$dw = [Win]::DwmGetWindowAttribute($win.Handle, 9, [ref]$origin, [Runtime.InteropServices.Marshal]::SizeOf($origin))
if ($dw -ne 0) { $origin = $rect }
$w = $rect.Right - $rect.Left
$h = $rect.Bottom - $rect.Top
if ($w -le 0 -or $h -le 0) { throw "нулевой размер окна ${w}x${h}" }
# смещение клиентской области внутри DWM-рамки
$clientLeft = $origin.Left; $clientTop = $origin.Top
Write-Host "захват ${w}x${h}"

$bmp = New-Object System.Drawing.Bitmap $w, $h
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($clientLeft, $clientTop, 0, 0, $bmp.Size)
$g.Dispose()

# --- проверка "не пустой" ----------------------------------------------------------
$colors = New-Object System.Collections.Generic.HashSet[int]
$step = [Math]::Max(1, [Math]::Floor([Math]::Min($w, $h) / 64))
for ($y = 0; $y -lt $h; $y += $step) {
    for ($x = 0; $x -lt $w; $x += $step) {
        [void]$colors.Add($bmp.GetPixel($x, $y).ToArgb())
    }
}
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()
Write-Host "сохранено: $Out"

if ($colors.Count -lt 2) {
    Write-Host "скриншот ПУСТОЙ: одноцветное изображение ($($colors.Count) цвет(ов) на сетке)"
    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
    exit 1
}
Write-Host "уникальных цветов на сетке: $($colors.Count) - окно отрисовано"

# --- завершение: главный процесс и его дети (агент, если был запущен) --------------
$children = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($proc.Id)" -ErrorAction SilentlyContinue)
foreach ($c in $children) {
    Write-Host "завершаю дочерний процесс $($c.Name) (PID $($c.ProcessId))"
    Stop-Process -Id $c.ProcessId -Force -ErrorAction SilentlyContinue
}
Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
Wait-Process -Id $proc.Id -Timeout 10 -ErrorAction SilentlyContinue
Write-Host 'готово'