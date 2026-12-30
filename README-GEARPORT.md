# Gearport 0.1.0

Gearport - локальный клиент для мышей, клавиатур, гарнитур и веб-камер Logitech (HID++ и UVC):
замена Logitech Options+, G HUB и LGS на Rust, без облака и телеметрии.

Три процесса: `gearport-desktop` (GUI), `gearport-agent` (фон), `gearport-overlay` (подсказки и Action Ring);
CLI - `gearport`; конфиг - `~/.config/gearport/config.toml`, данные - `~/.config/gearport`.
Установка: MSI из GitHub Releases `eightpaws/gearport`, версия 0.1.0.

Лицензии MIT/Apache-2.0, атрибуция апстрима - в `NOTICE`.
