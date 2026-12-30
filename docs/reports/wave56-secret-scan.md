# Волна 56: скан секретов и тире (N12)

Дата: 30.12.2026. Worktree `D:\work\gearport-wt\w14`, ветка
`wave56/secret-scan`, база `b337a4bc`. Сканирование только чтение:
`git log`/`show`/`diff` + `grep`, файлы хранилища секретов не открывались.

Сканер охватывал `b337a4bc..develop` (34 коммита, текущий пик
`7d2af359`),
то есть всю ветку wave55/56 до самого текущего пика develop, а не только
`8e0da322`, на котором стоит эта ветка. Два последних коммита (`8fb69da7`
bump 0.1.1, `0158a96e` тесты guard) просканированы отдельно.

## 1. Credentials - чисто

Скан по всем добавленным строкам (накопительный `git diff
b337a4bc..develop` и поштучный `git show` каждого коммита) на паттерны:
`ghp_`, `github_pat_`, `sk-`, `AKIA`, `BEGIN * PRIVATE KEY`,
`postgres(ql)://`, `mysql://`, `mongodb(+)://`, `redis://`, `amqp://`,
URL вида `scheme://user:pass@`, `Server=...;Password=*** 0 совпадений.

Бинарные файлы в диапазоне - только иконки (PNG/ICO/ICNS в
`design/icon/` и `crates/openlogi-agent/assets/`), секретов не содержат.

## 2. .hermes-tmp - чисто

`git ls-tree -r develop` и поименный список файлов всех 34 коммитов:
ни одного `.hermes-tmp*` в истории или в древе.

## 3. Атрибуция облачных моделей - чисто

- Все 34 коммита автор/коммиттер `Anton <anton@korovin.info>`; в телах нет
  `Co-authored-by`, `Generated with`, трееров `amp`/`noreply`.
- В добавленных строках контента нет строк `claude`, `copilot`, `chatgpt`,
  `gpt-3/4`, `gemini`, `generated with`, `co-authored`.
- Единственный "AI"-совбед в поиске сообщений - `unpair` (вложенное
  `ai`), ложное срабатывание.

## 4. Тире в документации - чисто

Новые/изменённые документы в диапазоне: `CHANGELOG.md`, `docs/USAGE.md`,
`docs/help/user-guide-0.1.md`, `docs/reports/acceptance-0.1.1.md`,
`docs/reports/wave55-review.md`. В добавленных строках - 0 совпадений с
символом U+2014 (em dash) и U+2013 (en dash).

Наблюдение вне скоупа проверки (доки), для сведения:

- 6 новых строк с U+2014 в комментариях кода: `features/mouse/view.rs` (3)
  и `features/mouse/view/tests.rs` (1) - коммит `27c4a19b`;
  `ui/version.rs` (2) - коммит `65c3dfe4`.
- Строка с U+2014 в `features/mouse/geometry.rs` - просто сдвиг уже
  существовавшей строки (была в `b337a4bc`, счётчик вхождений не менялся).

## Вердикт

CLEAN по всем четырём пунктам скана: credentials, .hermes-tmp,
атрибуция моделей, тире в документации. Авторство всех коммитов -
человеческое, тайных строк в диапазоне нет.