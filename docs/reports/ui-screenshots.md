# UI 0.1: скриншоты инспектора и мастера импорта

Дата: 28.12.2026. Ветка: `wave29/w2` (worktree `D:\work\gearport-wt\w2`, HEAD `55c981aa`).

## Задание

Снять скриншоты двух панелей UI 0.1 из собранного `gearport-desktop.exe`:
главное окно (уже есть `docs/reports/ui-0.1-main.png`), панель **Инспектор**
и окно **Мастера импорта**. Всю автоматизацию - через PowerShell + user32
(`SetCursorPos`/`mouse_event`). Отчёт - этот файл.

## Что сделано

1. **Сборка из HEAD.** `dist/` и `target/release/` содержали только
   `gearport.exe` + `gearport-desktop.exe` (релиз от 14:06, коммит `66b595b9`,
   без агента). Собрал через `D:\work\gearport\cargo-msvc.cmd`:
   `build -p gearport-agent -p gearport-desktop --release` -> `BUILD_EXIT=0`,
   `Finished release profile in 10m 51s` (только предупреждения:
   `dead_code` в `gearport-desktop` и `unused dependency gearport-permissions`
   в манифесте - предсуществующие, не блокируют). `gearport-agent.exe` (24.7 МБ)
   и `gearport-desktop.exe` (43.7 МБ) легли в `target/release/` рядом.
2. **Запуск.** `target/release/gearport-desktop.exe` (GUI, чистый IPC-клиент)
   сам поднял соседний `gearport-agent.exe`; реальное железо на машине
   подхвачено: мышь **G502 X LS** (`046d:409f`), **Lightspeed receiver
   `046dc547`**, камера **Logi C310 HD WebCam**.
3. **Клик по «Инспектор»** (кнопка в шапке, иконка `Info`) -> открылась правая
   read-панель `Инспектор: G502 X LS`: Модель G502 X LS, Тип Мышь,
   VID/PID `046d:409f`, источник Lightspeed receiver · Слот 1, транспорт,
   канал, слоты ресивера, камеры/микрофоны. -> `ui-0.1-inspector.png`.
4. **Клик по «Импорт»** (кнопка `home-import`, иконка `Folder`) -> окно
   `Мастер импорта`: шаг 1 `Источник` с переключателем G HUB/LGS и статусаами
   `Найден G HUB settings.db`, `Найдены профили LGS`,
   `Установлены и G HUB, и LGS: выберите один источник перед планом.`;
   шаги `Предпросмотр плана`, `Папка песочницы`
   (`%TEMP%\gearport-migrate-69376`), `Применить/Сверка/Откатить`, статус
   `Готово (код 0)`. -> `ui-0.1-import.png`.
5. **Завершение.** Процесс GUI + дочерний агент остановлены; висящих процессов
   `gearport-desktop`/`gearport-agent` не осталось.

## Ключевые факты (как требует задание)

1. **Агента в сборке не было.** `dist/` и `target/release/` не содержали
   `gearport-agent.exe`; GUI его не находил и показывал экран
   «Не удаётся связаться с фоновой службой». Лечится только сборкой агента из
   того же коммита (сделано). Панели без агента -   пустые/ошибочные, поэтому
   агент обязателен для осмысленного кадра.
2. **Foreground-lock с браузером.** На машине висят два окна браузера с Авито
   (`Яндекс.Браузер` 2456x1456 @(-8,-8) и `Microsoft Edge` 1360x900 @(362,68)),
   перекрывающие область окна Gearport. Обычный `SetForegroundWindow` из
   фонового PowerShell-процесса не отбирает foreground - первый клик по
   «Импорт» (1247,334) ушёл в браузер, а `CopyFromScreen` снял страницу Авито.
   Починено трюком `AttachThreadInput(foreground)` + `SetForegroundWindow` +
   `BringWindowToTop` в скрипте.
3. **Строка кнопок - у самого верха окна.** В релиз-кадре `Устройства` и кнопки
   (`Flow/Импорт/Инспектор/Настройки/Добавить`) лежат в верхней части
   клиентской области (y ~= 28 px), а не под нативным тайтлом (в первом
   debug-кадре ошибка чтения дала y ~= 70). Рабочие экран-координаты (origin
   `579,306`): `Инспектор` (1361,334), `Импорт` (1247,334).
4. **Реальность:** на машине стоят и G HUB, и LGS (агент `lghub_agent`
   активен), поэтому мастер импорта честно показал оба источника, а не
   «не найден».

## Скрипт автоматизации

Рабочий скрипт - `uiauto.ps1` (временный, в `…\cache\scratch\ui-shots\`,
в репозиторий не коммитится). Режимы:
`launch` / `windows` / `shot -Target largest|import` / `click -X -Y`
(`SetCursorPos` + `mouse_event` LEFTDOWN/LEFTUP) / `kill`; внутри -
`AttachThreadInput` для жёсткого вывода окна на передний план.
Сборка бинарников - только `D:\work\gearport\cargo-msvc.cmd`.

## Проверка

- Сборка: `cargo-msvc.cmd build -p gearport-agent -p gearport-desktop
  --release` -> `BUILD_EXIT=0`, `Finished … in 10m 51s`.
- PNG валидны (PIL): `ui-0.1-inspector.png` 1282x821 RGBA,
  `ui-0.1-import.png` 762x732 RGBA; `ui-0.1-main.png` 1280x820 (существующий,
  wave28 - не трогал).
- Содержимое подтверждено визуально (панель `Инспектор: G502 X LS`,
  мастер с `Найден G HUB settings.db` / `Найдены профили LGS`).
- После прогона `Get-Process gearport-desktop,gearport-agent` пуст - процесс
  и агент завершены.

## Итог

- `docs/reports/ui-0.1-inspector.png` - панель инспектора (реальные данные
  G502 X LS).
- `docs/reports/ui-0.1-import.png` - окно `Мастер импорта` (найдены G HUB и
  LGS).
- `docs/reports/ui-0.1-main.png` - главное окно (существовавший кадр,
  не менялся).
- Собранный из HEAD агент + десктоп в `target/release/`; процессов после
  прогона не осталось.