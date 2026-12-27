# LGS 9.04: где и в каком виде хранятся настройки

Обследование живого ПК: LGS 9.04.49 x64 RU (`HKLM\...\Logitech Gaming Software\version` = `9.04.49`),
`C:\Program Files\Logitech Gaming Software`, `%LOCALAPPDATA%\Logitech\Logitech Gaming Software`,
реестр HKCU/HKLM. Всё только чтение; значения приведены как есть, длинные списки обрезаны.
Дата снимка: 2026-12-28.

## Главный вывод

В LGS 9.x пользовательские настройки **не лежат в реестре**. Реестр хранит только
установку, локаль, флаги логирования и телеметрию. Всё содержательное (профили,
макросы, назначения, DPI, подсветка, скрипты) — в файлах
`%LOCALAPPDATA%\Logitech\Logitech Gaming Software\`.

## Файлы

| Путь (относительно `%LOCALAPPDATA%\Logitech\Logitech Gaming Software\`) | Что содержит |
|---|---|
| `settings.json` | Глобальные настройки приложения: текущий профиль, автозапуск, настройки профайлера, арлеты игр, LCD-флаги |
| `profiles\{GUID}.xml` | Один файл = один профиль устройства: макросы, назначения кнопок, DPI, подсветка, Lua-скрипт. На этом ПК ровно один файл: `profiles\{09D92D75-3C8C-4723-B06C-4090BCB899C0}.xml` (~48 КБ, имя `Профиль по умолчанию`, `lastplayeddate=2026-12-25`) |
| `ghubDevices.json` | Список USB PID (`"C084"`, `"405D"`, ...) — устройства, которые обслуживает G HUB, LGS их игнорирует. На этом ПК 38 записей |
| `Applets\<hash>\logi.cfg` | JSON-настройки арлетов (на этом ПК — LED-арлет Discord: `EFFECTS`-группа с булевыми `NEW_MENTION`, `AUTHORIZE_REQUEST`, ...). Hash каталога не совпадает с именем арлета |
| `Images\` | Кэш пользовательских картинок устройств (`G710Device.png`) |

Рядом, служебное (не настройки пользователя):

- `C:\Program Files\Logitech Gaming Software\LU_1\` — апдейтер (`LogitechUpdate.exe`,
  языковые каталоги, манифесты продукты/прошивки `LogitechUpdateProduct.xml`,
  `Product.LgsFw.xml`, публичный ключ `LogiKey.pub`);
- `C:\Program Files\Logitech Gaming Software\FWUpdate\` — прошивки;
- `%APPDATA%\Logitech\WEB\` — пусто; `C:\ProgramData\Logitech` отсутствует;
  `%APPDATA%\Logishrd\LGS8_setup` — остатки инсталлера.

## Реестр

| Ветка | Значения |
|---|---|
| `HKLM\Software\Logitech\Logitech Gaming Software` | `InstallDir`, `languageid=RUS`, `installtype=x64`, `flavour=Logitech`, `LUConfig=LU_1`, `version=9.04.49` |
| `HKLM\...\Logitech Gaming Software\ConfigMgr` | `Region=logitech`, `Locale=ru-RU`, `Language=RUS` |
| `HKCU\Software\Logitech\Logitech Gaming Software` | `Analytics=0`, `AnalyticsFirstTime=0`, `maxUpscaleResolution=0x320` (800) |
| `HKCU\...\Logitech Gaming Software\Log\<Компонент>` | `enabled=false` — почивтовый флаг логирования по модулю; список покрывает почти все драйверы (`G15Device`, `G710Device`, `DevBusHid`, `ECMA`, `LCDAPI`, ...) |
| `HKCU\Software\Logitech\LGHUB`, `HKLM\...\LGHUB` | Настройки G HUB (отдельный продукт), LGS их не читает |

## Профиль: `profiles\{GUID}.xml`

Корневой элемент `<profiles>`, пространство имён `http://www.logitech.com/Cassandra/2010.7/Profile`;
вложенные пространства `.../2010.1/Macros/{Keystroke,MouseFunction,Hotkeys,Natural,MultiKey,Function}`.
Один файл — один `<profile>`:

```xml
<profile name="Профиль по умолчанию" gameid="" gkeysdk="0" launchable="1"
         gpasupported="0" guid="{09D92D75-3C8C-4723-B06C-4090BCB899C0}"
         lastplayeddate="2026-12-25T21:58:55" lock="0">
  <description></description>
  <signature name="" value="" key="" executable=""/>
  ...
</profile>
```

Секции внутри профиля:

### 1. `<macros>` — макросы

Каждый `<macro>` несёт `name`, `guid`, `color` (ARGB, `4278246655` = `0xFF00DCFF` — дефолтный),
опционально `hidden`, `repeatmode` (`pressed` | `toggle`), `repeatdelay`, `devicecategory`.
Содержимое — ровно один из элементов:

- `<keystroke>` — клавиатура; `<key value="A"/>` плюс ноль или более `<modifier value="LSHIFT"/>`:

  ```xml
  <macro hidden="false" name="F3" guid="{B06BEC6C-...}" color="4278246655">
    <keystroke xmlns=".../2010.1/Macros/Keystroke">
      <key value="F11"/>
      <modifier value="LALT"/>
      <modifier value="LSHIFT"/>
    </keystroke>
  </macro>
  ```

- `<mousefunction>` — `<do task="..."/>`; на этом ПК встречались `leftclick`, `rightclick`,
  `middleclick`, `back`, `forward` (в этом макросе `direction` у `mousefunction` нет);
- `<hotkeys>` — `<do task="cut|copy|paste"/>`;
- `<function>` — `<do task="cycle_brightness|defaultdpi|dpiup|dpidown|dpishift|
  dpicycling|modeswitch"/>` — встроенные действия (DPI-сниппет, яркость, переключение
  нережимного G300/s);
- `<natural/>` — «обычные» клавиши, без изменения поведения (на этом ПК F1..F12,
  `hidden="true"`);
- `<multikey>` — последовательность с направлением:

  ```xml
  <macro repeatmode="toggle" name="click left" guid="{035A0274-...}" repeatdelay="25">
    <multikey xmlns=".../2010.1/Macros/MultiKey">
      <mousebutton button="left" direction="down"/>
    </multikey>
  </macro>
  ```

### 2. `<assignments>` — привязка кнопок к профилю

Блоки по категориям устройств (`devicecategory`): `Logitech.Gaming.Keyboard`,
`Logitech.Gaming.Function.Keyboard`, `Logitech.Gaming.Mouse`,
`Logitech.Gaming.Mouse.G300`, `Logitech.Gaming.LeftHandedController`,
`Logitech.Gaming.Speakers`.

```xml
<assignments devicecategory="Logitech.Gaming.Keyboard">
  <assignment shiftstate="1" backup="false" original="false"
              contextid="G1" macroguid="{FF54FEB5-843F-465A-B8BA-9CAA2C4B70B9}"/>
  ...
</assignments>
```

- `contextid` — кнопка устройства: `G1..G29`, `Button1..Button9` (у мыши);
- `shiftstate` — игровой сдвиг: `1` — обычный, `2`/`3` — слои G-Shift (у `Function.Keyboard`
  дополнительно встречался `4`); один и тот же `contextid` может иметь разные `macroguid`
  в разных сдвигах;
- `macroguid` — ссылка на `<macro>` внутри того же файла.

### 3. `<pointers>` — параметры курсора/указателя

```xml
<pointers>
  <pointer devicemodel="Logitech.Gaming.Mouse.G600">
    <mode shiftstate="1">
      <reportrate rate="500"/>
      <powermode value="2"/>
      <dpitable syncxy="1" shiftindex="0" defaultindex="0">
        <dpi x="1200" y="1200" enabled="1"/>
        <dpi x="2000" y="2000" enabled="0"/>
        ...
      </dpitable>
      <movement speed="-1" acceleration="1"/>
    </mode>
    <mode shiftstate="2"> ... </mode>
    <mode shiftstate="3"> ... </mode>
  </pointer>
</pointers>
```

`devicemodel` — класс/модель устройства (`Logitech.Gaming.Mouse.G600`, `Logitech.Gaming.Keyboard.G710`);
`shiftstate` дублирует слои; `dpitable` — ступени DPI с включённостью каждой и
`defaultindex`/`shiftindex` — текущий слот; `movement` — скорость и ускорение указателя.

### 4. `<backlight>` — подсветка

```xml
<backlight devicemodel="Logitech.Gaming.Mouse.G300">
  <mode shiftstate="1" color="#ff0000"/>
  <mode shiftstate="2" color="#00ff00"/>
  <mode shiftstate="3" color="#0000ff"/>
</backlight>
```

Один `<backlight>` на модель устройства, цвет на сдвиг. На этом ПК — G300 (_LED) и G710
(подсветка выключена: `#000000`).

### 5. `<script>` — Lua-скрипт профиля

```xml
<script>function OnEvent(event, arg)
  --OutputLogMessage("event = %s, arg = %s\n", event, arg);
end</script>
```

Один на профиль, в конце файла. Имена событий (`OnEvent`) и аргументы — контракт
Logitech-скриптового рантайма.

## `settings.json`

Ключи верхнего уровня: `analytics`, `current_profile_id`, `gameApplets`, `inputTracker`,
`lcd`, `mainapp`, `mainwindow`, `mobile`, `profiler`, `splashscreen`, `sync_effect_settings`.
Важные для нас:

- `current_profile_id`: `"{09D92D75-3C8C-4723-B06C-4090BCB899C0}"` — ссылка на файл профиля;
- `gameApplets["<путь|.арлета>.exe"]`: `id`, `name`, `launch.type`/`profile_guid`
  (например `Assetto Corsa` → `{9E6D8C2F-...}`, `type: "never"`, `profile_associated_but_game_not_found`),
  `support.arx`, `support.led` — привязка профиля к запуску игры (автопереключение);
- `profiler`: `defaultProfile`, `lastProfile`, `autoScannedForGames`,
  `recordMultiKeyMacroDelays`, `enableQuickMacroDelays`, LCD-флаги;
- `mainapp.autostart`, `mainwindow.lastUsedDevice`.

## Что можно импортировать в Gearport

| Конструкция LGS | Импорт в Gearport | Заметки |
|---|---|---|
| `<assignments>` `contextid`→`macroguid` | Ребайндинг кнопок (per-device, per-shift) | `contextid` → наша кнопка; `macroguid` → действие; слои `shiftstate` → варианты сдвига/моды |
| `<macro><keystroke>` | Макрос/последовательность клавиш | Описывается напрямую; имя и `guid` сохраняем для сопоставления |
| `<macro><mousefunction><do task=.../>` | Встроенные действия: `leftclick`/`rightclick`/`middleclick`/`back`/`forward` | Отображение `task` → действие каталога |
| `<do task="dpiup/dpidown/defaultdpi/dpicycling">` | Цикл/ступени DPI | Только если устройство это поддерживает |
| `<do task="cycle_brightness">`, `<backlight>` | Управление подсветкой | Color `#RRGGBB` → пресет LED |
| `<dpitable>` | Ступени DPI + текущий слот | `syncxy`, `enabled`, `defaultindex` — напрямую |
| `<reportrate>`, `<movement>` | Частота опроса, скорость/ускорение курсора | `reportrate` — пишется на устройство |
| `gameApplets` | Пер-апп профили по пути `.exe` | Ключ уже в формате пути; прямым переиспользуется |
| `ghubDevices.json` | Сигнатура «обслуживается G HUB» | ПIDs можно использовать как подсказку конфликтов |
| `<script>` (Lua) | **Не импортируется** | У Gearport нет скриптового рантайма; требует явного решения (маппинг событий или отказ) |
| `repeatmode`/`repeatdelay` | Повторы макросов | `pressed`/`toggle` + задержка в мс |
| `<signature>` | Не переносим | Подпись/привязка исполняемых файлов LGS |

Ограничения по вышел вывод из обследования: профили хранятся только на диске и в
permission-памяти устройства; `images/` и `Applets/` — кэш, не источник истины;
реестр для настроек устройств бесполезен (только `Log\*`-флаги и `maxUpscaleResolution`).
