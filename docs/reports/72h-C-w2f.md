# Отчёт (72h-C-w2f): `--plan` в `tools/vendor_autostart_audit.py`

Дата: 28.12.2026. Ветка: `wave17/w2`, worktree `D:\work\gearport-wt\w2`.
Зона: `tools/vendor_autostart_audit.py`,
`tools/tests/test_vendor_autostart_audit.py`, этот отчёт. Крейт-код,
спека и чужие файлы не тронуты.

## Что сделано

Режим `--plan` формирует план блокировки автоустановки софта
производителя (контракт - `docs/specs/vendor-autoinstall-block.md`,
§3-§7) без применения к системе:

- `BlockPlan` / `PlanItem`: дата, версия, `applied=false`, элементы
  плана (id, область, объект, текущее состояние, команда применения,
  EXACT-откат по спеке §9) и summary по действиям.
- `plan_registry_policies`: команды `reg add` для 5 политик §3-§5
  (Device Metadata, WU-драйверы, поиск драйверов, DenyDeviceIDs,
  DenyDeviceIDsRetroactive); откат - `reg delete` при отсутствии
  значения или `reg add` со старым значением. Жёсткая граница §5 п.1:
  HWID железа `USB\VID_046D` в запрет-списке даёт `fix`-элемент
  (удаление нарушения, не железа).
- `plan_vendor_services`: `sc config <svc> start= disabled` + EXACT-
  откат исходного `Start` (§7); уже отключённые/отсутствующие -
  `freeze` (без изменений).
- `plan_autorun`: `reg delete` для записей Logitech/G HUB в
  `Run`/`StartupApproved` + `reg add`-откат исходным значением.
- `plan_tasks`: `schtasks /change /tn ... /disable` + `/enable`-откат
  для вендорских задач планировщика.
- `collect_host_data`: реальный сбор (только `KEY_READ` /
  `schtasks /query`) в словарь `build_plan`; ошибки сбора
  (реестр/schtasks) не роняют план, а фиксируются в `notes`
  ("план неполон").
- `collect_autorun` теперь возвращает полный путь ключа
  (`HKCU\Software\...\Run`), поэтому команда `reg delete` в плане
  и в рекомендациях аудита - реальный путь, а не заглушка.
- Вывод `--plan`: JSON в stdout (`--plan`) или файл (`--plan OUT`);
  `render_plan_markdown` для человекочитаемого вида. Выходной код
  0 - план всегда строится (это не аудит, а план).
- `--mock --plan` - план по фиктивным данным без обращения к хосту.

Гарантия: ни одна команда не выполняется - в плане только текст.
Read-only-гарантии (KEY_READ, `schtasks /query` единственный
subprocess-вызов, отсутствие примитивов записи) сохранены и
покрыты тестами.

## Проверка

- `python tools/tests/test_vendor_autostart_audit.py` - 33 теста
  (21 существующий + 12 новых `TestPlanMode`), OK:
  JSON-сериализация и `applied=false`; `set`+`reg delete`-откат для
  отсутствующей политики; `set`+EXACT-откат старым значением;
  `freeze` при совпадении; `disable`+EXACT для службы;
  `fix`-элемент для HWID железа и отсутствие для чужого VID;
  `remove`+откат для авторана; `disable`/`/enable` для задачи;
  `skip-tasks`; `--mock --plan` через подпроцесс (rc=0, валидный
  JSON); markdown-рендер ("План не применён").
- Соседние тесты `tools/tests/` (4 файла) - OK.
- Реальный прогон `--plan` на Windows 11 (только чтение): 10
  элементов (5 `set`, 2 `disable`, 1 `freeze`, 2 `remove`), ошибок
  сбора нет; авторан `LGHUB` и `Launch LCore` с полными путями
  `HKCU\...\Run` / `HKLM\...\Run`.
- `--mock --plan OUT.json` - файловый режим работает (12 элементов),
  временные файлы удалены, в репозиторий ничего не клалось.
- Rust-код не менялся, сборка не требовалась.

## Итог

`--plan` готов: список политик/ключей для блокировки вендорского
автоустановки софта с командами и EXACT-откатом, без применения.
Применение по спеке §9 (бэкап -> применить -> проверить -> откат
по журналу) - отдельный шаг, вне зоны этой волны.

```
git add -A && git commit -m "wave17: autostart-plan"
```