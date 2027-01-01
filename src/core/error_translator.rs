use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ErrorHint {
    pub code: String,
    pub title: String,
    pub cause: String,
    pub action: String,
    pub raw: String,
}

/// Переводит сырые ошибки Xray, sing-box, tun2proxy, Wintun, reqwest и Windows API
/// в понятные русские карточки с причиной и конкретным действием.
pub fn translate_error(raw: &str) -> Option<ErrorHint> {
    let low = raw.to_lowercase();

    // 1. Happ / зашифрованные ссылки
    if low.contains("happ://crypt") || low.contains("happ://") {
        return Some(ErrorHint {
            code: "SUB_ENCRYPTED".into(),
            title: "Зашифрованная ссылка Happ".into(),
            cause: "Telegram-бот выдал проприетарную ссылку формата happ://crypt, ключ расшифровки которой закрыт внутри приложения Happ.".into(),
            action: "Запроси у Telegram-бота обычную https://-ссылку подписки (для v2rayN / sing-box / универсальную) и вставь её в раздел «Подписки».".into(),
            raw: truncate_raw(raw),
        });
    }

    // 2. Wintun / TUN конфликты и права
    if (low.contains("wintun") || low.contains("tun") || low.contains("adapter") || low.contains("interface"))
        && (low.contains("access is denied")
            || low.contains("permission denied")
            || low.contains("privilege")
            || low.contains("requires elevation"))
    {
        return Some(ErrorHint {
            code: "TUN_NO_ADMIN".into(),
            title: "Недостаточно прав для создания TUN-адаптера".into(),
            cause: "Windows запретила создание виртуального сетевого адаптера Wintun или изменение таблицы маршрутов без прав администратора.".into(),
            action: "Перезапусти FloweryXray от имени администратора или временно переключи режим на «Системный прокси».".into(),
            raw: truncate_raw(raw),
        });
    }

    if low.contains("0x000004df")
        || low.contains("failed to register rings")
        || ((low.contains("wintun") || low.contains("tun"))
            && (low.contains("already exists")
                || low.contains("in use")
                || low.contains("busy")
                || low.contains("failed to create adapter")
                || low.contains("error creating interface")))
    {
        return Some(ErrorHint {
            code: "TUN_BUSY".into(),
            title: "TUN-адаптер занят другим процессом".into(),
            cause: "Другой VPN-клиент (например, Happ, оставшийся в фоне sing-box/tun2proxy) удерживает виртуальный интерфейс Wintun.".into(),
            action: "Закрой Happ и нажми «Очистить зависшие процессы» в разделе «Логи» или «Настройки», затем подключись снова.".into(),
            raw: truncate_raw(raw),
        });
    }

    if low.contains("wintun.dll") && (low.contains("not found") || low.contains("cannot find") || low.contains("no such file")) {
        return Some(ErrorHint {
            code: "WINTUN_MISSING".into(),
            title: "Не найден драйвер wintun.dll".into(),
            cause: "В папке ядер отсутствует wintun.dll — возможно, он не был скачан или удалён антивирусом.".into(),
            action: "Открой «Настройки → Ядра» и нажми «Скачать / Обновить», либо добавь папку данных FloweryXray в исключения Защитника Windows.".into(),
            raw: truncate_raw(raw),
        });
    }

    // 3. Занятый порт
    if low.contains("address already in use")
        || low.contains("only one usage of each socket address")
        || low.contains("bind: ") && low.contains("10048")
    {
        return Some(ErrorHint {
            code: "PORT_IN_USE".into(),
            title: "Локальный порт уже занят".into(),
            cause: "Другая программа (или зависший процесс Xray/sing-box/Happ) уже слушает выбранный SOCKS/HTTP-порт.".into(),
            action: "Смени локальные порты в «Настройки → Сеть» (например, 10808 → 10818) или заверши старые процессы.".into(),
            raw: truncate_raw(raw),
        });
    }

    // 4. REALITY / TLS / сертификаты
    if low.contains("reality") && (low.contains("fail") || low.contains("invalid") || low.contains("mismatch") || low.contains("shortid") || low.contains("publickey")) {
        return Some(ErrorHint {
            code: "REALITY_FAIL".into(),
            title: "Ошибка рукопожатия VLESS REALITY".into(),
            cause: "Не совпадает publicKey (pbk), shortId (sid), SNI или системное время на ПК сильно отличается от реального.".into(),
            action: "Обнови подписку (ключи могли смениться) и проверь точную синхронизацию времени Windows.".into(),
            raw: truncate_raw(raw),
        });
    }

    if low.contains("x509:") || low.contains("certificate") && (low.contains("expired") || low.contains("unknown authority") || low.contains("not valid")) {
        return Some(ErrorHint {
            code: "TLS_CERT".into(),
            title: "Ошибка TLS-сертификата".into(),
            cause: "Сертификат сервера просрочен, не совпадает с SNI/доменом или перехватывается сетью/антивирусом.".into(),
            action: "Проверь дату и время в Windows. Если это подписка от бота — обнови её или выбери другой сервер.".into(),
            raw: truncate_raw(raw),
        });
    }

    // 5. Hysteria2 / QUIC / UDP
    if (low.contains("hysteria") || low.contains("quic"))
        && (low.contains("timeout") || low.contains("no recent network activity") || low.contains("handshake"))
    {
        return Some(ErrorHint {
            code: "HYSTERIA_UDP".into(),
            title: "Не удалось установить QUIC/Hysteria2-соединение".into(),
            cause: "Провайдер может резать или ограничивать UDP-трафик на этот порт, либо сервер временно недоступен.".into(),
            action: "Попробуй VLESS/REALITY (TCP) сервер из той же локации или смени ядро.".into(),
            raw: truncate_raw(raw),
        });
    }

    // 6. Геобазы и отсутствующие бинарники
    if (low.contains("geoip.dat") || low.contains("geosite.dat"))
        && (low.contains("not found") || low.contains("no such file") || low.contains("open ") || low.contains("cannot find"))
    {
        return Some(ErrorHint {
            code: "GEO_MISSING".into(),
            title: "Отсутствуют гео-базы geoip.dat / geosite.dat".into(),
            cause: "Выбрано правило маршрутизации по странам/доменам, но файлы гео-баз ещё не загружены.".into(),
            action: "Открой «Настройки → Ядра» и скачай свежие гео-базы, либо временно выбери пресет «Весь трафик».".into(),
            raw: truncate_raw(raw),
        });
    }

    if (low.contains("program not found") || low.contains("os error 2") || low.contains("cannot find the file specified"))
        && (low.contains("xray") || low.contains("sing-box") || low.contains("tun2proxy"))
    {
        return Some(ErrorHint {
            code: "CORE_MISSING".into(),
            title: "Бинарник ядра не найден".into(),
            cause: "Файл xray.exe, sing-box.exe или tun2proxy-bin.exe ещё не скачан или был перемещён/удалён антивирусом.".into(),
            action: "Открой «Настройки → Ядра» и нажми «Скачать», чтобы загрузить официальный релиз с GitHub.".into(),
            raw: truncate_raw(raw),
        });
    }

    // 7. Конфиг / несовместимые поля (не путаем обычные [Warning] deprecated с фатальной ошибкой!)
    if low.contains("unknown field")
        || low.contains("failed to parse json")
        || low.contains("decode config")
        || low.contains("invalid config")
        || (low.contains("deprecated") && low.contains("removed") && !low.contains("[warning]"))
    {
        return Some(ErrorHint {
            code: "CONFIG_INVALID".into(),
            title: "Ошибка в конфигурации сервера или ядра".into(),
            cause: "Ядро не приняло один из параметров JSON-конфига (возможно, устаревшее или нестандартное поле из подписки).".into(),
            action: "Попробуй переключить ядро для этого сервера (Xray ↔ sing-box) или обнови ядро до свежей версии. Детали в «Скопировать отчёт».".into(),
            raw: truncate_raw(raw),
        });
    }

    // 8. Ошибки сети / таймаут / сброс
    if low.contains("connection refused") || low.contains("10061") {
        return Some(ErrorHint {
            code: "CONN_REFUSED".into(),
            title: "Сервер отклонил подключение".into(),
            cause: "Порт сервера закрыт, сервер перезагружается или сменил адрес.".into(),
            action: "Обнови подписку и проверь сервер через реальный URL-тест (HTTP 204).".into(),
            raw: truncate_raw(raw),
        });
    }

    if low.contains("wsarecv") || low.contains("connection reset") || low.contains("forcibly closed") || low.contains("10054") {
        return Some(ErrorHint {
            code: "CONN_RESET".into(),
            title: "Соединение сброшено удалённой стороной или DPI".into(),
            cause: "Сеть/провайдер оборвал соединение во время рукопожатия или передачи данных.".into(),
            action: "Попробуй другой сервер/локацию или переключись между VLESS/REALITY и Hysteria2.".into(),
            raw: truncate_raw(raw),
        });
    }

    if low.contains("timed out") || low.contains("deadline exceeded") || low.contains("10060") {
        return Some(ErrorHint {
            code: "TIMEOUT".into(),
            title: "Истёк таймаут подключения".into(),
            cause: "Сервер не ответил вовремя — пакеты теряются, сервер недоступен или нет интернета.".into(),
            action: "Проверь интернет без VPN, попробуй другой сервер или увеличь таймаут в настройках пинга.".into(),
            raw: truncate_raw(raw),
        });
    }

    // 9. Ошибки подписки HTTP
    if low.contains("status 403") || low.contains("403 forbidden") {
        if low.contains("github") || low.contains("api.github") {
            return Some(ErrorHint {
                code: "GITHUB_RATE_LIMIT".into(),
                title: "Лимит запросов GitHub API (HTTP 403)".into(),
                cause: "GitHub временно ограничил запросы без токена с твоего IP.".into(),
                action: "Подожди несколько минут или включи скачивание через активный прокси в настройках.".into(),
                raw: truncate_raw(raw),
            });
        }
        return Some(ErrorHint {
            code: "SUB_403".into(),
            title: "Сервер подписки отклонил запрос (403)".into(),
            cause: "Telegram-бот мог заблокировать запрос из-за неподходящего User-Agent или отсутствия заголовка HWID.".into(),
            action: "В настройках подписки включи «Отправлять HWID» и выбери User-Agent «Happ/2.0» или «v2rayN/7.0».".into(),
            raw: truncate_raw(raw),
        });
    }

    if low.contains("status 401") || low.contains("401 unauthorized") || low.contains("status 404") || low.contains("404 not found") {
        return Some(ErrorHint {
            code: "SUB_INVALID_URL".into(),
            title: "Ссылка подписки недействительна или истекла".into(),
            cause: "Сервер подписки вернул ошибку доступа (401/404).".into(),
            action: "Проверь срок действия подписки и скопируй свежую ссылку из Telegram-бота.".into(),
            raw: truncate_raw(raw),
        });
    }

    // 10. DNS
    if low.contains("no such host") || low.contains("failed to lookup address") || low.contains("dns error") || low.contains("name resolution") {
        return Some(ErrorHint {
            code: "DNS_FAIL".into(),
            title: "Ошибка разрешения доменного имени (DNS)".into(),
            cause: "Не удалось получить IP-адрес сервера — нет интернета или системный DNS заблокирован/недоступен.".into(),
            action: "Проверь подключение к сети или укажи надёжный DNS (1.1.1.1 / 8.8.8.8 / DoH) в «Настройки → DNS».".into(),
            raw: truncate_raw(raw),
        });
    }

    // 11. Процесс неожиданно завершился / антивирус
    if low.contains("operation did not complete successfully because the file contains a virus")
        || low.contains("os error 225")
        || low.contains("os error 5")
    {
        return Some(ErrorHint {
            code: "AV_BLOCKED".into(),
            title: "Запуск заблокирован антивирусом или системой".into(),
            cause: "Защитник Windows или сторонний антивирус заблокировал исполняемый файл ядра или wintun.dll.".into(),
            action: "Добавь папку данных FloweryXray (%APPDATA%\\FloweryXray\\bin) в исключения Защитника Windows.".into(),
            raw: truncate_raw(raw),
        });
    }

    // 12. sing-box / Xray специфичные TUN-ошибки
    if low.contains("unsupported") && (low.contains("protocol") || low.contains("hysteria")) {
        return Some(ErrorHint {
            code: "PROTO_UNSUPPORTED".into(),
            title: "Протокол не поддерживается выбранным ядром".into(),
            cause: "Текущее ядро не умеет работать с этим типом подключения (например, Hysteria2 в старой конфигурации Xray).".into(),
            action: "Переключи ядро для этого сервера на sing-box (или Xray для JSON-конфигов Xray).".into(),
            raw: truncate_raw(raw),
        });
    }

    if low.contains("no suitable route") || low.contains("network is unreachable") {
        return Some(ErrorHint {
            code: "NO_ROUTE".into(),
            title: "Маршрут до сервера недоступен".into(),
            cause: "Система не нашла сетевой маршрут до удалённого сервера (возможно, оборвался Wi-Fi/Ethernet или конфликт маршрутов TUN).".into(),
            action: "Проверь физическое подключение, отключи другие VPN и попробуй переподключиться.".into(),
            raw: truncate_raw(raw),
        });
    }

    if low.contains("ядро завершилось до открытия порта") {
        return Some(ErrorHint {
            code: "CORE_EXITED_EARLY".into(),
            title: "Ядро сразу закрылось при запуске".into(),
            cause: "Процесс Xray или sing-box завершился с ошибкой до того, как успел открыть локальный порт.".into(),
            action: "Попробуй переключить ядро для этого сервера (Xray ↔ sing-box), нажми «Очистить процессы» или открой «Логи».".into(),
            raw: truncate_raw(raw),
        });
    }

    if low.contains("таймаут ожидания локального порта") {
        return Some(ErrorHint {
            code: "LOCAL_PORT_TIMEOUT".into(),
            title: "Ядро не успело запуститься вовремя".into(),
            cause: "Выбранный порт может быть заблокирован, занят другой программой или ядро зависло при загрузке конфига.".into(),
            action: "Нажми «Очистить процессы» и попробуй снова, либо переключи режим на «Системный прокси» или смени порты в «Настройках».".into(),
            raw: truncate_raw(raw),
        });
    }

    if low.contains("tun2proxy завершился сразу") {
        return Some(ErrorHint {
            code: "TUN2PROXY_FAILED".into(),
            title: "Не удалось запустить адаптер tun2proxy".into(),
            cause: "Драйвер Wintun или виртуальный адаптер не смог подняться — часто мешает другой VPN или старый процесс.".into(),
            action: "Переключи режим на «TUN» (нативный) или «Прокси», либо закрой другой VPN и нажми «Очистить процессы».".into(),
            raw: truncate_raw(raw),
        });
    }

    if low.contains("error sending request for url") {
        let is_github_api = low.contains("api.github.com");
        return Some(ErrorHint {
            code: if is_github_api { "GITHUB_API_BLOCKED" } else { "HTTP_SEND_FAIL" }.into(),
            title: if is_github_api {
                "Недоступен api.github.com (подмена DNS или блокировка)"
            } else {
                "Не удалось отправить сетевой запрос"
            }
            .into(),
            cause: "Сервер не ответил, сработал таймаут или системный DNS вернул недоступный IP-адрес.".into(),
            action: if is_github_api {
                "Обнови FloweryXray — загрузка ядер теперь идёт напрямую через github.com без api.github.com."
            } else {
                "Проверь интернет, DNS или включи загрузку через активный локальный прокси."
            }
            .into(),
            raw: truncate_raw(raw),
        });
    }

    None
}

fn truncate_raw(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() > 360 {
        let mut out: String = trimmed.chars().take(360).collect();
        out.push('…');
        out
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_happ_encrypted() {
        let h = translate_error("happ://crypt3/abcd1234").unwrap();
        assert_eq!(h.code, "SUB_ENCRYPTED");
    }

    #[test]
    fn detects_port_in_use() {
        let h = translate_error("listen tcp 127.0.0.1:10808: bind: Only one usage of each socket address").unwrap();
        assert_eq!(h.code, "PORT_IN_USE");
    }

    #[test]
    fn detects_reality_failure() {
        let h = translate_error("REALITY verification failed: invalid shortId").unwrap();
        assert_eq!(h.code, "REALITY_FAIL");
    }

    #[test]
    fn detects_tun_busy() {
        let h = translate_error("Wintun: failed to create adapter: already exists").unwrap();
        assert_eq!(h.code, "TUN_BUSY");
    }

    #[test]
    fn detects_wintun_register_rings_error() {
        let h = translate_error(
            "Failed to register rings: Попытка выполнить операцию инициализации, которая уже проведена. (Code 0x000004DF)",
        )
        .unwrap();
        assert_eq!(h.code, "TUN_BUSY");
    }

    #[test]
    fn detects_sub_403() {
        let h = translate_error("HTTP status 403 Forbidden from https://bot.example.com/sub").unwrap();
        assert_eq!(h.code, "SUB_403");
    }

    #[test]
    fn translates_connection_startup_errors() {
        let h1 = translate_error("Ядро завершилось до открытия порта 10808 (код: exit code: 23)").unwrap();
        assert_eq!(h1.code, "CORE_EXITED_EARLY");
        let h2 = translate_error("Таймаут ожидания локального порта 127.0.0.1:10808").unwrap();
        assert_eq!(h2.code, "LOCAL_PORT_TIMEOUT");
        let h3 = translate_error("tun2proxy завершился сразу после запуска (код: 1)").unwrap();
        assert_eq!(h3.code, "TUN2PROXY_FAILED");
    }
}
