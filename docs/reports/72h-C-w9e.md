# 72h-C-w9e: тесты `tools/vendor_autostart_audit.py --plan` и `tools/usbpcap_g710_parse.py`

Дата: 28.12.2026. Ветка: `wave22/w9`, worktree `D:\work\gearport-wt\w9`.
Зона: `tools/tests/test_vendor_autostart_audit.py`, этот отчёт.
Продакшн-код (`tools/*.py`, крейты) не менялся.

## Что сделано

Инвентаризация показала, что оба набора тестов уже существовали и были
полными:

- `tools/tests/test_vendor_autostart_audit.py` - 35 тестов: политики реестра
  (§3-§5), вендорские службы (§7), авторан с негативным regex
  (`--atlogin` не ловится), задачи планировщика, сериализация отчёта,
  guarantee read-only (запрет write-примитивов и `/change` в коде), и режим
  `--plan` (14 тестов: set/freeze по политикам, EXACT-откаты, `disable`
  служб, `remove` авторана, `fix` HWID железа, `/disable` задач,
  JSON-CLI `--mock --plan`).
- `tools/tests/test_usbpcap_g710_parse.py` - синтетический USBPcap:
  LE/BE/nano глобальные заголовки, магические числа, DLT-проверка,
  обрезанные файлы, декодеры репортов 3/5/6/8/9, NKRO, `expect_for_report`
  для фикстур, `build_fixture` (ошибки: нет дескриптора, пустой DUT,
  неизвестный INT-репорт, битый game-mode), интероп с `differential_runner`
  и CLI (код 0/2/3, `--force`).

Добавлены два недостающих теста в `TestPlanMode` (волна 22):

1. `test_plan_writes_json_file` - `--plan OUT.json` пишет валидный
   `BlockPlan` (`kind = gearport-autostart-block-plan`, `applied = false`)
   в файл, не только в stdout.
2. `test_collect_errors_become_plan_notes` - ошибки сбора данных
   (смоделирован `collect_host_data` c `errors`) не валят `--plan`:
   они попадают в заметки плана (`ошибка сбора (план неполон): ...`),
   код возврата 0.

## Проверка

- `python -m pytest` - недоступен в этом окружении (нет модуля),
  прогон через `python -m unittest discover -s tools/tests`:
  **153 теста, OK** (до правок: 151; сначала прогон выявил опечатку
  в новом тесте - `import tempfile` - исправлено, повторный прогон OK).
- Тесты не трогают реальный реестр, планировщик и устройства:
  только фиктивные словари/списки, `--mock`, `tempfile`,
  подпроцессы с аргументами `--mock`/`--plan`.

## Итог

| Набор | Тестов | Статус |
|---|---|---|
| vendor_autostart_audit (включая --plan) | 35 | OK |
| usbpcap_g710_parse | 52 | OK |
| differential_runner | 27 | OK |
| migrate_plan | 17 | OK |
| sandbox_apply | 22 | OK |
| Всего | 153 | OK |

Rust-сборка не требовалась (только Python-инструменты); `cargo-msvc.cmd`
не использовался.

Откат правок: `git checkout -- tools/tests/test_vendor_autostart_audit.py`
(или `git revert` коммита волны 22).