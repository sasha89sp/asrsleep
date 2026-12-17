# AsrSleep

Минималистичное приложение (Rust + Slint + Kotlin): переводит ноутбук на Windows в режим **сна** по ежедневному расписанию и удалённо — со смартфона Android по Wi-Fi (локальная сеть).

## Сборка (GitHub Actions)
1. Загрузите **все файлы** архива (включая `Cargo.lock` и папку `.github`) в новый репозиторий GitHub.
2. Вкладка **Actions** → сборка стартует сама (или *Run workflow*).
3. Артефакты:
   - `AsrSleep-Windows` → `AsrSleep.exe` (портативный, без установки)
   - `AsrSleep-Android` → `AsrSleep-debug.apk` (приложение + виджет «Сон»)

## Windows
- Настройки лежат в `config.json` рядом с `AsrSleep.exe` (реестр не используется).
- Крестик сворачивает окно в трей; меню трея: «Открыть» / «Выход». Левый клик по иконке тоже открывает окно.
- При первом запуске разрешите доступ в брандмауэре (частная сеть) — иначе телефон не достучится до порта.
- Автозапуск: `Win + R` → `shell:startup` → ярлык на `AsrSleep.exe`. Чтобы окно не всплывало при входе, добавьте в ярлык аргумент `--tray`.
- HTTP: `POST /sleep` с заголовком `X-Token` (200 / 403), `GET /ping` → 200.
- Сон выполняется вызовом `SetSuspendState(0,0,0)` — именно сон, не гибернация.

## Android
1. Установите APK (разрешите установку из неизвестных источников).
2. Введите IP-адрес ПК, порт и токен из окна Windows-приложения — сохраняется автоматически.
3. Кнопка «Усыпить ПК» или виджет «AsrSleep — Сон» на рабочем столе (2×1 — иконка и подпись, 1×1 — только иконка). Виджет читает тот же `config.json`.

## Структура
```
Cargo.toml / Cargo.lock / build.rs
src/{main,lib,config,windows_app,android_app}.rs
ui/app.slint               # общий интерфейс (is-android переключает режим)
assets/icon.png, icon.ico
android/                   # Gradle + Kotlin (MainActivity, SleepWidgetProvider)
.github/workflows/build.yml
```
