# LGS 9.04: где хранятся профили, настройки и привязки

Дата исследования: 27.12.2026. Хост: Windows 11, пользователь Greensneak.
Версия LGS (HKLM): 9.04.49, установлена в `C:\Program Files\Logitech Gaming Software`.

Общий вывод: LGS 9.04 НЕ хранит пользовательское состояние в ветках
HKCU\Software\Logitech. Все данные лежат в одном каталоге под
%LOCALAPPDATA%, а реестр используется только для служебного (логирование,
установка, аналитика).

## 1. Реестр

### 1.1 HKCU\Software\Logitech\Logitech Gaming Software

Полный sniff (`reg query /s`) дал только три значения и поддерево логов:

    Analytics      REG_DWORD 0x0     (телеметрия выключена)
    AnalyticsFirstTime REG_DWORD 0x0
    maxUpscaleResolution REG_DWORD 0x320
    Log\<Component>  "enabled" = "false"  (~40 компонентов: Applets, DevBus*,
        G100Device..G9xDevice, LCD*, LuaScript, MainApp, PnpMgr, Profiler, ...)

Это настройки ведения логов и телеметрии, не данные устройства. Пользовательских
ключей с профилями или привязками здесь нет. Вывод: HKCU целиком НЕ нужет для
импорта, за исключением двух булевых значений, которые можно прочитать как
"молчаливый режим".

### 1.2 HKLM\SOFTWARE\Logitech\Logitech Gaming Software (установочный)

    InstallDir = C:\Program Files\Logitech Gaming Software
    languageid = RUS
    installtype = x64
    flavour    = Logitech
    LUConfig   = LU_1
    version    = 9.04.49
    ConfigMgr\Region   = logitech
    ConfigMgr\Locale   = ru-RU
    ConfigMgr\Language = RUS

Годно только как признак установки для `detect` (версия, путь установки).

### 1.3 Прочее

`reg query HKCU\Software\Logitech` (28.12.2026, перепроверено) даёт ПЯТЬ
подветок: `DriverInstaller`, `Gaming Profile 7 Updater`,
`Gaming Software 7 Updater`, `LGHUB`, `Logitech Gaming Software`.
Отдельного чистого "Gaming" ключа нет. `LGHUB` — ветка G HUB
(отдельный продукт), для LGS-импорта не используется.

### 1.4 HKLM Uninstall

`HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Logitech
Gaming Software` существует (не `<GUID>`):
`DisplayName = Logitech Gaming Software 9.04`,
`DisplayVersion = 9.04.49`, `Publisher = Logitech Inc.`,
`UninstallString = ...uninstallhlpr.exe ...`. Годен как признак
установки для `detect`.

## 2. Каталог пользователя (главное)

%LOCALAPPDATA%\Logitech\Logitech Gaming Software
= C:\Users\Greensneak\AppData\Local\Logitech\Logitech Gaming Software (~1.2 МБ)

(Note: путь в задании был ".../Logitech/Gaming Software", фактический каталог
называется "Logitech Gaming Software".)

Содержимое:

| Путь | Что хранит | Роль для импорта |
|---|---|---|
| `profiles\{GUID}.xml` | Полный профиль устройства: привязки кнопок, макросы, DPI-таблицы, подсветка, Lua-скрипт | ГЛАВНЫЙ ТЕЛЕЦ |
| `settings.json` | Активный/дефолтный профиль, привязка игра->профиль, `lastUsedDevice`, автозапуск, настройки LCD-апплетов, `ghubDevices` | КОНТЕКСТ: что сейчас выбрано |
| `ghubDevices.json` | Перечень USB PID ("C084", "405D", ...) устройств, обслуживаемых G HUB | СПРАВОЧНЫЙ (маркер пересечения, не мигрируется) |
| `Images\*.png` | Кэш иконок устройств (G710Device.png) | НЕ мигрировать (воспроизводится) |
| `Applets\<hash>\logi.cfg` | Настройки отдельных апплетов (LED-эффекты Mumble) | НЕ мигрировать (утиль, не привязки устройства) |

### 2.1 Формат `profiles\{GUID}.xml`

Один файл = один профиль. Пространства имён 2010.7 (профиль)
и 2010.1 (макросы). Разделы:

    <profile name gameid gkeysdk launchable gpasupported guid
             lastplayeddate lock>
      <macros>
        <macro name guid repeatmode repeatdelay hidden color>
          <keystroke>  <key value/> <modifier value/> ... </keystroke>
          <mousefunction> <do task="back|dpiup|..."/> </mousefunction>
          <multikey> <mousebutton direction="down|up"/> ... </multikey>
          <hotkeys|function|natural>
        </macro>
      </macros>
      <assignments devicecategory="Logitech.Gaming.{Keyboard|Mouse|
                          Function.Keyboard|LeftHandedController|Mouse.G300|Speakers}">
        <assignment shiftstate="1|2|3" backup original contextid="G1..|Button1.."
                    macroguid="{GUID}"/>
      </assignments>
      <pointers>
        <pointer devicemodel="Logitech.Gaming.Mouse.G600">
          <mode shiftstate>
            <reportrate rate="500"/>
            <powermode value="2"/>
            <dpitable syncxy shiftindex defaultindex>
              <dpi x y enabled/>   (до 5 уровней на режим)
            </dpitable>
            <movement speed acceleration/>
          </mode>
        </pointer>
      </pointers>
      <backlight devicemodel="...">
        <mode shiftstate color="#rrggbb"/>
      </backlight>
      <script> ... Lua ... </script>
    </profile>

Ключевые для импорта атрибуты: `shiftstate` (1=норм, 2=G-сдвиг, 3=доп. сдвиг),
`contextid` (в живом профиле `{09D92D75-…}.xml` — `G1..G29` и
`Button1..Button9`; перепроверено 28.12.2026), `macroguid` -> ссылка на
макрос; по `devicecategory`/`devicemodel` определяется тип устройства
(Logitech.Gaming.Mouse.G600 и т.д.).

`settings.json` связывает GUID -> текущее состояние:

    current_profile_id / profiler.defaultProfile / profiler.lastProfile
    gameApplets["<путь к exe>"].launch.type = "never" (тип привязки игры)
    mainwindow.lastUsedDevice = "Logitech.Gaming.Keyboard.G710"
    mainapp.autostart, splashscreen.G560_first

### 2.2 Данные, НЕ являющиеся секретами

Ни в `profiles\*.xml`, ни в `settings.json`, ни в `ghubDevices.json` нет
учетных данных, токенов, паролей, ссылок на аккаунты. Есть только локальные
пути (LCore, Mumble) и GUID. Секреты не извлекались и не переносились.

### 2.3 Рядом, но НЕ LGS

- `%APPDATA%\Logitech\WEB` - пуст (нет roam-данных LGS).
- `%LOCALAPPDATA%\Logitech\` содержит ТОЛЬКО каталог `Logitech
  Gaming Software` (проверено 28.12.2026): подкаталога `GHUB` нет.
  Данные G HUB лежат в `%LOCALAPPDATA%\LGHUB` (отдельный продукт:
  `settings.db`, `privacy_settings.db`, `integrations\`, ...), не
  пуст и не в зоне LGS.
- `C:\Program Files\Logitech Gaming Software\` - ресурсы установки:
  `Applets\` (LCD-плагины), `ArxApplets\` (игровые интеграции), `SDK\`,
  `LU_1\` (локали апдейтера, LUpdate*.xml), `Drivers\`, `FWUpdate\`,
  `Resources\` (изображения устройств). Только чтение, не данные пользователя;
  для импорта не нужны. `LU_1` - служебный каталог апдейтера, как пример
  "прошивка/апдейтер" ресурса.
- HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\
  `Logitech Gaming Software` - существует, см. §1.4 (версия 9.04.49).

## 3. Белый список для будущего импорта

### Включить (читать и мигрировать)

| Путь | Почему |
|---|---|
| `%LOCALAPPDATA%\Logitech\Logitech Gaming Software\profiles\{GUID}.xml` | Привязки кнопок, макросы, DPI, подсветка, скрипты - ядро LG-данных |
| `%LOCALAPPDATA%\Logitech\Logitech Gaming Software\settings.json` | Текущий/дефолтный профиль, игра->профиль, lastUsedDevice, автозапуск |

### Включить как маркеры (только чтение)

| Что | Почему |
|---|---|
| `ghubDevices.json` | Список пересечения с G HUB (защита от конфликта) |
| HKLM `...\Logitech Gaming Software` (version, InstallDir) | detect: LGS установлен/версия |
| HKCU `...\Logitech Gaming Software` -> `Analytics`, `AnalyticsFirstTime` | Проверка "молчаливый" режим; НЕ копировать |

### Исключить (не трогать при импорте)

- HKCU\Software\Logitech\Logitech Gaming Software\Log\* (и все `enabled`)
- `Images\` (кэш)
- `Applets\*\logi.cfg`
- `C:\Program Files\Logitech Gaming Software\**` (установка)
- `%APPDATA%\Logitech\**`
- `%LOCALAPPDATA%\Logitech\GHUB\**`

### Выводы для импортера

1. Единственный источник привязок/профилей - `profiles\{GUID}.xml`;
   `settings.json` нужен только для порядка выбора и игровых ассоциаций.
2. Маппинг наблюдается: `devicecategory` -> тип устройства; `devicemodel` в
   `<pointer>`/`<backlight>` -> модель; `shiftstate` -> режим; `contextid` ->
   контекст кнопки (G-клавиша или номер кнопки мыши).
3. Нет ветки HKCU с пользовательскими данными - не нужно искать реестр.
4. Поля `mobile.service_guid` (settings.json) - служебный, не мигрировать.