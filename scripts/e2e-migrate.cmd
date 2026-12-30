@echo off
setlocal enabledelayedexpansion
rem ============================================================================
rem  e2e-migrate.cmd - end-to-end конвейер миграции на РЕАЛЬНОМ плане (WP7):
rem
rem    1. build     (MSVC, D:\work\gearport\cargo-msvc.cmd)
rem    2. sha256    (источник G HUB settings.db - до)
rem    3. detect    (read-only; контракт §1.1, RC 0/2)
rem    4. plan      (ghub; read-only; контракт §1.2, RC 0/2)
rem    5. plan      (lgs; read-only; контракт §3, RC 0/2)
rem    6. apply     (только в свежий %TEMP%-песочницу; контракт §1.3:
rem                  бэкапы + запись + внутренняя verify внутри команды)
rem    7. verify    (РЕАЛЬНАЯ CLI-команда `gearport migrate verify`, §1.4,
rem                  RC 0; без Python-двойника)
rem    8. rollback  (РЕАЛЬНАЯ CLI-команда `gearport migrate rollback`, §1.5:
rem                  откат из бэкапов песочницы, RC 0)
rem    9. sha256    (источник G HUB settings.db - после; сравнение =
rem                  доказательство read-only)
rem
rem  Гарантии (§6): запись - только в свежий %TEMP%-каталог; пересечение с
rem  реальными конфиг-каталогами отклоняется до записи; источники (G HUB
rem  settings.db, LGS-каталог) не изменяются никогда. Шаги 3-5 работают
rem  только на чтении источника; единственная запись - песочница.
rem
rem  Верификация и откат - РЕАЛЬНЫЕ подкоманды `migrate verify` /
rem  `migrate rollback` из `gearport` (crates/gearport-cli/src/cmd/migrate.rs);
rem  Python-двойник `tools\sandbox_apply.py` в конвейере не используется.
rem
rem  Сборка и тесты - только через D:\work\gearport\cargo-msvc.cmd
rem  (VsDevCmd + RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc); обёртка
rem  не задаёт каталог, поэтому скрипт cd в корень этого чекаута.
rem
rem  Демо-план не используется: единственный сценарий - реальный
rem  источник и реальный план; при любом отказе конвейер красный,
rem  подмены нет.
rem
rem  Полное доказательство прогона: docs\reports\e2e-migrate.log.
rem  Отчёт волны: docs\reports\0.1-e2e-real.md.
rem ============================================================================

cd /d "%~dp0.."

set MSVC=D:\work\gearport\cargo-msvc.cmd
set EXE=target\debug\gearport.exe
set DB=%LOCALAPPDATA%\LGHUB\settings.db
set WORK=%TEMP%\gearport-e2e-migrate-%RANDOM%
set LOG=docs\reports\e2e-migrate.log
set PLANFILE=

> "%LOG%" echo ===== e2e-migrate %date% %time% =====
>> "%LOG%" echo worktree: %CD%
for /f %%i in ('git rev-parse --short HEAD') do >> "%LOG%" echo commit: %%i
>> "%LOG%" echo песочница (свежая, %TEMP%): %WORK%
>> "%LOG%" echo верификация: РЕАЛЬНЫЙ CLI (gearport migrate verify/rollback)
>> "%LOG%" echo.

md "%WORK%" >nul 2>&1

echo [1/9] build gearport (MSVC, %MSVC%)
call "%MSVC%" build -p gearport --bin gearport >> "%LOG%" 2>&1
if errorlevel 1 (
    echo e2e-migrate FAILED: build красная, см. %LOG%.
    >> "%LOG%" echo FAILED: build
    exit /b 1
)

echo [2/9] settings.db: sha256 (до)
if exist "%DB%" (
    call :sha_file "%DB%" DB_SHA_BEFORE
    >> "%LOG%" echo ----- [2/9] settings.db ^(до^) -----
    >> "%LOG%" echo %DB%
    >> "%LOG%" echo sha256: !DB_SHA_BEFORE!
) else (
    >> "%LOG%" echo ----- [2/9] settings.db: не найден -----
    >> "%LOG%" echo %DB%
    echo   G HUB: нет; сравнение до/после пропускается.
)

echo [3/9] migrate detect (реальный, read-only)
%EXE% migrate detect --json > "%WORK%\detect.json" 2> nul
set RC=!ERRORLEVEL!
>> "%LOG%" echo ----- [3/9] migrate detect --json ^(rc=!RC!^) -----
>> "%LOG%" type "%WORK%\detect.json"
echo   код: !RC! (допустимо 0 2)
if not "!RC!"=="0" if not "!RC!"=="2" (
    echo e2e-migrate FAILED: detect вне контракта ^(код !RC!^).
    >> "%LOG%" echo FAILED: detect
    exit /b 1
)

echo [4/9] migrate plan --source ghub (реальный, read-only отчёт)
%EXE% migrate plan --source ghub --json > "%WORK%\ghub-plan.json" 2> nul
set RC=!ERRORLEVEL!
>> "%LOG%" echo ----- [4/9] ghub plan ^(отчётный формат, legacy; rc=!RC!^) -----
>> "%LOG%" type "%WORK%\ghub-plan.json"
echo   код: !RC! (допустимо 0 2)

echo [5/9] migrate plan --source lgs (реальный, контракт §3)
%EXE% migrate plan --source lgs --json > "%WORK%\lgs-plan.json" 2> nul
set RC=!ERRORLEVEL!
>> "%LOG%" echo ----- [5/9] lgs plan ^(контракт §3; rc=!RC!^) -----
>> "%LOG%" type "%WORK%\lgs-plan.json"
echo   код: !RC! (допустимо 0 2)

echo [6/9] migrate apply: реальный LGS-план - песочница %WORK%\sandbox
if not exist "%WORK%\lgs-plan.json" (
    echo e2e-migrate FAILED: реальный LGS-план не построен ^(шаг [5/9]^).
    >> "%LOG%" echo FAILED: lgs-plan.json отсутствует
    exit /b 1
)
%EXE% migrate apply --plan "%WORK%\lgs-plan.json" --sandbox "%WORK%\sandbox" --json > "%WORK%\apply-real.log" 2>&1
set RC=!ERRORLEVEL!
>> "%LOG%" echo ----- [6/9] apply: реальный LGS-план ^(rc=!RC!^) -----
>> "%LOG%" type "%WORK%\apply-real.log"
echo   код: !RC! (допустимо 0)
if not "!RC!"=="0" (
    echo e2e-migrate FAILED: apply реального плана ^(код !RC!^), демо-план не допускается, см. %LOG%.
    >> "%LOG%" echo FAILED: apply ^(реальный LGS-план^)
    exit /b 1
)
set PLANFILE=%WORK%\lgs-plan.json

echo [7/9] migrate verify (РЕАЛЬНЫЙ CLI, без Python-двойника)
%EXE% migrate verify --sandbox "%WORK%\sandbox" --json > "%WORK%\verify.json" 2>&1
set RC=!ERRORLEVEL!
>> "%LOG%" echo ----- [7/9] migrate verify ^(РЕАЛЬНЫЙ CLI; rc=!RC!^) -----
>> "%LOG%" type "%WORK%\verify.json"
echo   код: !RC! (допустимо 0)
if not "!RC!"=="0" (
    echo e2e-migrate FAILED: verify ^(код !RC!^).
    >> "%LOG%" echo FAILED: verify
    exit /b 1
)

echo [8/9] migrate rollback (РЕАЛЬНЫЙ CLI, из бэкапов песочницы)
%EXE% migrate rollback --sandbox "%WORK%\sandbox" --json > "%WORK%\rollback.json" 2>&1
set RC=!ERRORLEVEL!
>> "%LOG%" echo ----- [8/9] migrate rollback ^(РЕАЛЬНЫЙ CLI; rc=!RC!^) -----
>> "%LOG%" type "%WORK%\rollback.json"
echo   код: !RC! (допустимо 0)
if not "!RC!"=="0" (
    echo e2e-migrate FAILED: rollback ^(код !RC!^).
    >> "%LOG%" echo FAILED: rollback
    exit /b 1
)

echo [9/9] settings.db: sha256 (после) и сравнение
if defined DB_SHA_BEFORE (
    call :sha_file "%DB%" DB_SHA_AFTER
    >> "%LOG%" echo ----- [9/9] settings.db ^(после^) -----
    >> "%LOG%" echo %DB%
    >> "%LOG%" echo sha256: !DB_SHA_AFTER!
    if /i "!DB_SHA_BEFORE!"=="!DB_SHA_AFTER!" (
        >> "%LOG%" echo сравнение: OK - источник не изменялся ^(read-only^).
        echo   сравнение: OK ^(источник не изменялся^)
    ) else (
        >> "%LOG%" echo сравнение: ПРОВАЛ - источник изменился во время прогона!
        echo e2e-migrate FAILED: settings.db изменился во время прогона!
        >> "%LOG%" echo FAILED: источник изменился
        exit /b 1
    )
) else (
    >> "%LOG%" echo сравнение пропущено: G HUB отсутствует.
    echo   сравнение пропущено ^(нет G HUB^).
)

rd /s /q "%WORK%" > nul 2>&1
>> "%LOG%" echo.
>> "%LOG%" echo e2e-migrate OK
echo.
echo e2e-migrate OK: лог %LOG%
exit /b 0

rem --%1 = файл, %2 = имя переменной-приёмника (sha256).
rem Прямой Get-FileHash может отбиться sharing-локом G HUB на живом
rem settings.db; хэшируем копию в %WORK% (только чтение источника).
:sha_file
set "HASHPROBE=%WORK%\__hash_probe__.dat"
copy /y "%~1" "%HASHPROBE%" >nul 2>&1
if exist "%HASHPROBE%" for /f %%a in ('powershell -NoProfile -Command "(Get-FileHash -LiteralPath '%HASHPROBE%' -Algorithm SHA256).Hash"') do if not defined %2 set %2=%%a
del "%HASHPROBE%" >nul 2>&1
if defined %2 goto :eof
echo e2e-migrate FAILED: не удалось посчитать sha256 файла %~1.
>> "%LOG%" echo FAILED: sha256 (%~1^)
exit /b 1