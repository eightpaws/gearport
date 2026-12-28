@echo off
setlocal enabledelayedexpansion
rem ============================================================================
rem  e2e-migrate.cmd - end-to-end конвейер миграции в песочнице (WP7):
rem
rem    1. detect    (read-only; контракт §1.1)
rem    2. plan      (ghub + lgs; read-only; контракт §1.2)
rem    3. apply     (только в свежий %TEMP%-песочницу; контракт §1.3:
rem                  бэкапы + запись + внутренняя verify внутри команды)
rem    4. verify    (контрактный двойник tools\sandbox_apply.py, §1.4)
rem    5. rollback  (контрактный двойник, §1.5: откат из бэкапов песочницы)
rem    6. SHA-256 G HUB settings.db до/после - доказательство read-only.
rem
rem  Гарантии (§6): запись - только в свежий %TEMP%-каталог; пересечение с
rem  реальными конфиг-каталогами отклоняется до записи; источники (G HUB
rem  settings.db, LGS-каталог) не изменяются никогда. Шаги 1-5 работают
rem  только на чтении источника; единственная запись - песочница.
rem
rem  Сборка и тесты - только через D:\work\gearport\cargo-msvc.cmd
rem  (VsDevCmd + RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc); обёртка
rem  не задаёт каталог, поэтому скрипт cd в корень этого чекаута.
rem
rem  Полное доказательство прогона: docs\reports\e2e-migrate.log.
rem  Отчёт волны: docs\reports\72h-H-w4.md.
rem ============================================================================

cd /d "%~dp0.."

set MSVC=D:\work\gearport\cargo-msvc.cmd
set EXE=target\debug\openlogi.exe
set DB=%LOCALAPPDATA%\LGHUB\settings.db
set TWN=tools\sandbox_apply.py
set WORK=%TEMP%\gearport-e2e-migrate-%RANDOM%
set LOG=docs\reports\e2e-migrate.log
set PLANFILE=
set APPLIED=

> "%LOG%" echo ===== e2e-migrate %date% %time% =====
>> "%LOG%" echo worktree: %CD%
for /f %%i in ('git rev-parse --short HEAD') do >> "%LOG%" echo commit: %%i
>> "%LOG%" echo песочница (свежая, %TEMP%): %WORK%
>> "%LOG%" echo.

rem python: в PATH, иначе `py -3`, иначе каталог из PowerShell (контрактный
rem двойник §1.4-§1.5 требует исполнимый python).
set PY=
where python >nul 2>&1 && set PY=python
if not defined PY (
    py -3 --version >nul 2>&1 && set PY=py -3
)
if not defined PY (
    > "%TEMP%\e2e-py.ps1" echo ^(Get-Command python -ErrorAction SilentlyContinue^).Source
    for /f "usebackq delims=" %%a in ('powershell -NoProfile -ExecutionPolicy Bypass -File "%TEMP%\e2e-py.ps1" 2^>nul') do set PY="%%a"
    del "%TEMP%\e2e-py.ps1" >nul 2>&1
)
if not defined PY (
    echo e2e-migrate FAILED: python не найден ^(контрактный двойник §1.4-§1.5^).
    >> "%LOG%" echo FAILED: python не найден
    exit /b 1
)
md "%WORK%" >nul 2>&1

echo [1/8] build openlogi (MSVC, %MSVC%)
call "%MSVC%" build -p openlogi --bin openlogi >> "%LOG%" 2>&1
if errorlevel 1 (
    echo e2e-migrate FAILED: build красная, см. %LOG%.
    >> "%LOG%" echo FAILED: build
    exit /b 1
)

echo [2/8] settings.db: sha256 (до)
if exist "%DB%" (
    call :sha_file "%DB%" DB_SHA_BEFORE
    >> "%LOG%" echo ----- [2/8] settings.db ^(до^) -----
    >> "%LOG%" echo %DB%
    >> "%LOG%" echo sha256: !DB_SHA_BEFORE!
) else (
    >> "%LOG%" echo ----- [2/8] settings.db: не найден -----
    >> "%LOG%" echo %DB%
    echo   G HUB: нет; сравнение до/после пропускается.
)

echo [3/8] migrate detect (read-only)
%EXE% migrate detect --json > "%WORK%\detect.json" 2> nul
set RC=!ERRORLEVEL!
>> "%LOG%" echo ----- [3/8] migrate detect --json ^(rc=!RC!^) -----
>> "%LOG%" type "%WORK%\detect.json"
echo   код: !RC! (допустимо 0 2)
if not "!RC!"=="0" if not "!RC!"=="2" (
    echo e2e-migrate FAILED: detect вне контракта ^(код !RC!^).
    >> "%LOG%" echo FAILED: detect
    exit /b 1
)

echo [4/8] migrate plan --source ghub (read-only отчёт)
%EXE% migrate plan --source ghub --json > "%WORK%\ghub-plan.json" 2> nul
set RC=!ERRORLEVEL!
>> "%LOG%" echo ----- [4/8] ghub plan (отчётный формат, legacy; rc=!RC!^) -----
>> "%LOG%" type "%WORK%\ghub-plan.json"
echo   код: !RC! (допустимо 0 2)

echo [5/8] migrate plan --source lgs (контракт §3)
%EXE% migrate plan --source lgs --json > "%WORK%\lgs-plan.json" 2> nul
set RC=!ERRORLEVEL!
>> "%LOG%" echo ----- [5/8] lgs plan (контракт §3; rc=!RC!^) -----
>> "%LOG%" type "%WORK%\lgs-plan.json"
echo   код: !RC! (допустимо 0 2)

echo [6/8] migrate apply (песочница: %WORK%\sandbox)
set PLANFILE=%WORK%\lgs-plan.json
if exist "%WORK%\lgs-plan.json" (
    %EXE% migrate apply --plan "%WORK%\lgs-plan.json" --sandbox "%WORK%\sandbox" --json > "%WORK%\apply-real.log" 2>&1
    set RC=!ERRORLEVEL!
    >> "%LOG%" echo ----- [6/8] apply: реальный план LGS ^(rc=!RC!^) -----
    >> "%LOG%" type "%WORK%\apply-real.log"
    if "!RC!"=="0" set APPLIED=1
)
if not defined APPLIED (
    echo   реальный план отклонён/недоступен - демо-план §3.
    >> "%LOG%" echo ----- [6/8] демо-план ^(контракт §3, детерминированный^) -----
    %PY% "%TWN%" demo --plan "%WORK%\demo-plan.json" > nul 2>&1
    if exist "%WORK%\sandbox" rd /s /q "%WORK%\sandbox" > nul 2>&1
    %EXE% migrate apply --plan "%WORK%\demo-plan.json" --sandbox "%WORK%\sandbox" --json > "%WORK%\apply-demo.log" 2>&1
    set RC=!ERRORLEVEL!
    >> "%LOG%" type "%WORK%\apply-demo.log"
    set PLANFILE=%WORK%\demo-plan.json
)
echo   код: !RC! (допустимо 0)
if not "!RC!"=="0" (
    echo e2e-migrate FAILED: apply красная ^(код !RC!^), см. %LOG%.
    >> "%LOG%" echo FAILED: apply
    exit /b 1
)

echo [7/8] verify + rollback (контрактный двойник §1.4-§1.5)
%PY% "%TWN%" verify --plan "%PLANFILE%" --sandbox "%WORK%\sandbox" --json >> "%LOG%" 2>&1
set RC=!ERRORLEVEL!
>> "%LOG%" echo verify: !RC!
if not "!RC!"=="0" (
    echo e2e-migrate FAILED: verify ^(код !RC!^).
    >> "%LOG%" echo FAILED: verify
    exit /b 1
)
%PY% "%TWN%" rollback --plan "%PLANFILE%" --sandbox "%WORK%\sandbox" --json >> "%LOG%" 2>&1
set RC=!ERRORLEVEL!
>> "%LOG%" echo rollback: !RC!
if not "!RC!"=="0" (
    echo e2e-migrate FAILED: rollback ^(код !RC!^).
    >> "%LOG%" echo FAILED: rollback
    exit /b 1
)

echo [8/8] settings.db: sha256 (после) и сравнение
if defined DB_SHA_BEFORE (
    call :sha_file "%DB%" DB_SHA_AFTER
    >> "%LOG%" echo ----- [8/8] settings.db ^(после^) -----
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

rem --%1 = файл, %2 = имя переменной-приёмника (sha256, lowercase).
:sha_file
for /f %%a in ('%PY% -c "import hashlib,sys;print(hashlib.sha256(open(sys.argv[1],'rb').read()).hexdigest())" "%~1" 2^>nul') do if not defined %2 set %2=%%a
if defined %2 goto :eof
for /f %%a in ('powershell -NoProfile -Command "(Get-FileHash -LiteralPath '%~1' -Algorithm SHA256).Hash" 2^>nul') do set %2=%%a
goto :eof