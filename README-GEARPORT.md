# Gearport 0.1.2

Gearport - локальный клиент для мышей, клавиатур, гарнитур и веб-камер Logitech (HID++ и UVC):
замена Logitech Options+, G HUB и LGS на Rust, без облака и телеметрии.

Три процесса: `gearport-desktop` (GUI), `gearport-agent` (фон), `gearport-overlay` (подсказки и Action Ring);
CLI - `gearport`; конфиг - `~/.config/gearport/config.toml`, данные - `~/.config/gearport`.
Установка: MSI из GitHub Releases `eightpaws/gearport`, версия 0.1.2.

Обновления только предлагаются: проверка показывает доступную версию и даёт
кнопки `Check` / `Download & Install` / `Later` (`Restart` - после установки);
автоматически ничего не скачивается и не устанавливается. Камера открывается
только по явному действию пользователя.

G710+ (`046d:c24d`): подсветка, игровой режим, M-светодиоды и слои профиля в
своей карточке; без встроенной памяти макросов (макросы остаются в LGS/G HUB)
и без обработки Win-lock.

Лицензии MIT/Apache-2.0, атрибуция апстрима - в `NOTICE`.
