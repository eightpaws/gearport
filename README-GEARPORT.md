# Gearport 0.1.2

Gearport - локальный клиент для мышей, клавиатур, гарнитур и веб-камер Logitech (HID++ и UVC):
замена Logitech Options+, G HUB и LGS на Rust, без облака и телеметрии.

Три процесса: `gearport-desktop` (GUI), `gearport-agent` (фон), `gearport-overlay` (подсказки и Action Ring);
CLI - `gearport`; конфиг - `~/.config/gearport/config.toml`, данные - `~/.config/gearport`.
Установка: MSI из GitHub Releases `eightpaws/gearport`, версия 0.1.2.

Обновления только предлагаются: приложение показывает доступную версию и
даёт кнопки `Check` / `Download & Install` / `Restart`; автоматически
ничего не скачивается и не устанавливается. Камера открывается только по
явному действию пользователя.

Лицензии MIT/Apache-2.0, атрибуция апстрима - в `NOTICE`.
