# FloweryXray

[![Release](https://img.shields.io/github/v/release/KarlMerkel/FloweryXray?style=flat-square)](https://github.com/KarlMerkel/FloweryXray/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg?style=flat-square)](LICENSE)
![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20(beta)%20%7C%20macOS%20(beta)-informational?style=flat-square)

> [!IMPORTANT]
> **FloweryXray — только бесплатный клиент с открытым кодом.** Своих VPN-серверов внутри нет: для работы нужна `https://`-ссылка подписки от твоего VPN-провайдера или Telegram-бота (проприетарные ссылки `happ://crypt` не поддерживаются).

Лёгкий нативный VPN/прокси-клиент для **Windows, Linux (beta) и macOS (beta)** на **Rust** (`egui`/`eframe` + `tokio`), созданный как прозрачная и стабильная альтернатива Happ Desktop. Поддерживает два равноправных ядра — **Xray-core** и **sing-box** — и подписки Telegram-ботов.

![FloweryXray Dashboard](docs/screenshots/dashboard.jpg)

## Скачать

Готовые сборки с контрольными суммами `SHA-256` лежат на странице [Releases](https://github.com/KarlMerkel/FloweryXray/releases):
- **Windows (x64):** `flowery-xray-windows-x64.exe`
- **Linux (x64, beta):** `flowery-xray-linux-x64` (`chmod +x` перед запуском)
- **macOS (arm64, beta):** `flowery-xray-macos-arm64` (`chmod +x`, при блокировке Gatekeeper — `xattr -d com.apple.quarantine`)

## Возможности

- **Без фоновых служб (нет ошибки 1058):** ядра запускаются напрямую в Windows **Job Object** (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) — при закрытии или сбое клиента дочерние процессы гарантированно завершаются.
- **Три режима работы:** `TUN (нативный)`, `TUN (tun2proxy)` и `Системный прокси` (с резервным сохранением/восстановлением реестра Windows при сбоях, сне и завершении сеанса).
- **Обработка сна и пробуждения Windows:** `WM_POWERBROADCAST` + `WM_ENDSESSION` (+ детектор скачка часов для Modern Standby) с автоматическим сбросом прокси перед сном и переподключением после пробуждения.
- **Два ядра:** переключение `Xray` ↔ `sing-box` глобально или для каждого отдельного сервера, загрузка свежих релизов и гео-баз с GitHub (минуя `api.github.com`, если он недоступен через системный DNS).
- **Поддержка подписок Telegram-ботов:** URI-списки (`vless://`, `vmess://`, `trojan://`, `ss://`, `hysteria2://`) и полные JSON-конфиги Xray/sing-box (с сохранением `balancers`, `burstObservatory` и резервных `outbounds`). При ошибке обновления существующие серверы не удаляются.
- **Понятный момент подключения:** пошаговый прогресс из 4 этапов с таймером, безопасная отмена, честная проверка `HTTP 204` (`VerifyState`) и перевод сырых ошибок на русский.
- **Удобный список серверов:** умный поиск **«Найти лучший»** (TCP-отсев → пакетный `HTTP 204` для топ-24 → автовыбор), избранное, переименование, фильтры, скрытие ошибок, векторные флаги стран и контекстное меню по ПКМ.
- **Маршрутизация и профили приложений:** пресеты (`Весь трафик`, `Обход РФ и LAN`, `Только список`), свои правила доменов/IP/CIDR и **несколько сохраняемых профилей Per-App Proxy** (встроенный выбор из запущенных `.exe`; нативно работает в `sing-box · TUN (нативный)`).
- **Контроль IP и скорости:** живой график `↓ / ↑` и счётчик сессии (Win32 `GetIfTable2`), проверка внешнего IP и утечки (`IP скрыт` / `Не изменился!`).
- **Подробный журнал и диагностика:** все действия с фильтрами, скрытием секретов и кнопкой копирования диагностического отчёта.

## Приватность и безопасность

- Открытый исходный код под лицензией **MIT**.
- Нет Sentry, скрытой телеметрии или сторонних проверочных серверов.
- Локальные прокси-порты (`SOCKS5` / `HTTP`) привязываются строго к `127.0.0.1`, а не к `0.0.0.0`.
- Отправка заголовка `x-hwid` включается и выключается отдельно для каждой подписки.

## Планы

- Поддержка **WireGuard / AmneziaWG** и обновление подписок из трея (отложено на следующие версии).

## Первый запуск на Windows (SmartScreen)

Так как `flowery-xray.exe` пока не подписан платным сертификатом, при первом запуске Windows может показать синее окно **«Система Windows защитила ваш компьютер»**. Это стандартное поведение для новых open-source утилит с GitHub:

1. Нажми **«Подробнее»** → **«Выполнить в любом случае»**.
2. При желании сверь контрольную сумму файла с `.sha256` из релиза:
   ```powershell
   Get-FileHash -Algorithm SHA256 .\flowery-xray-windows-x64.exe
   ```

## Сборка (Windows)

Требуется установленный toolchain Rust (`x86_64-pc-windows-msvc`).

```powershell
# Запуск тестов (без запроса UAC)
cargo test --quiet

# Релизная сборка (встраивает манифест requireAdministrator)
cargo build --release
```

Готовый файл появится в `target\release\flowery-xray.exe`. Пользовательские данные, ядра, логи и `state.json` хранятся в `%APPDATA%\FloweryXray\`.

Также настроен workflow [.github/workflows/release.yml](.github/workflows/release.yml): при пуше тега `v*` (или ручном запуске) автоматически прогоняются тесты, собираются бинарники под Windows, Linux и macOS и публикуется релиз с контрольными суммами `SHA-256`.

## Лицензия

[MIT](LICENSE)
