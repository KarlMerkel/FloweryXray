use std::time::Duration;

use chrono::Utc;
use serde_json::Value;
use uuid::Uuid;

use crate::core::logger::{AppLogger, LogCategory};
use crate::core::models::{Protocol, ServerProfile, Subscription, SubscriptionUserInfo};
use crate::core::uri_parser::{decode_base64_flexible, parse_uri};
use crate::platform::hwid::DeviceIdentity;

pub const UA_PRESETS: &[(&str, &str)] = &[
    ("Happ/2.0.0 (Windows)", "Happ/2.0.0 (Windows)"),
    ("v2rayN/7.10.0", "v2rayN/7.10.0"),
    ("sing-box/1.12.0", "sing-box/1.12.0"),
    ("FloweryXray/0.1.0", "FloweryXray/0.1.0"),
];

pub struct SubscriptionFetchResult {
    pub title: Option<String>,
    pub user_info: Option<SubscriptionUserInfo>,
    pub update_interval_hours: Option<u32>,
    pub support_url: Option<String>,
    pub servers: Vec<ServerProfile>,
    pub skipped_lines: usize,
    pub format_detected: String,
}

pub async fn fetch_subscription(
    sub: &Subscription,
    device: &DeviceIdentity,
    proxy_url: Option<&str>,
    logger: &AppLogger,
) -> Result<SubscriptionFetchResult, String> {
    let url = sub.url.trim();
    if url.starts_with("happ://") {
        let msg = "Ссылка happ://crypt использует закрытое шифрование Happ. Возьми обычную https://-ссылку подписки у Telegram-бота.";
        logger.error(LogCategory::Sub, "Импорт подписки", msg, Some(url.chars().take(48).collect()));
        return Err(msg.into());
    }
    if !url.starts_with("http://") && !url.starts_with("https://") {
        let msg = "URL подписки должен начинаться с https:// или http://";
        logger.error(LogCategory::Sub, "Проверка URL подписки", msg, Some(url.to_string()));
        return Err(msg.into());
    }

    logger.info(
        LogCategory::Sub,
        "Загрузка подписки",
        format!("Запрос «{}»", sub.name),
        Some(format!(
            "UA: {} | HWID: {} | Прокси: {}",
            sub.user_agent,
            if sub.send_hwid { "вкл" } else { "выкл" },
            proxy_url.unwrap_or("напрямую")
        )),
    );

    let mut builder = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .danger_accept_invalid_certs(false);
    if let Some(p) = proxy_url {
        if let Ok(proxy) = reqwest::Proxy::all(p) {
            builder = builder.proxy(proxy);
        }
    }
    let client = builder
        .build()
        .map_err(|e| format!("Ошибка создания HTTP-клиента: {e}"))?;

    let mut req = client.get(url).header("User-Agent", sub.user_agent.trim());
    if sub.send_hwid {
        req = req
            .header("x-hwid", &device.hwid)
            .header("x-device-os", "Windows")
            .header("x-ver-os", &device.os_version)
            .header("x-device-model", &device.device_model);
        logger.trace(
            LogCategory::Sub,
            "HWID-заголовки",
            format!("Отправляем x-hwid={}… ({})", &device.hwid[..8.min(device.hwid.len())], device.device_model),
        );
    }

    let resp = req.send().await.map_err(|e| {
        let mut chain = vec![e.to_string()];
        let mut src = std::error::Error::source(&e);
        while let Some(s) = src {
            chain.push(s.to_string());
            src = s.source();
        }
        let full = chain.join(" → ");
        let err = format!("Сетевая ошибка при загрузке подписки: {full}");
        logger.error(LogCategory::Sub, "Ошибка запроса подписки", &err, Some(full));
        err
    })?;

    let status = resp.status();
    let headers = resp.headers().clone();
    logger.debug(
        LogCategory::Sub,
        "Ответ сервера подписки",
        format!("HTTP {status}"),
        Some(format!(
            "profile-title={:?}, userinfo={:?}, interval={:?}",
            headers.get("profile-title"),
            headers.get("subscription-userinfo"),
            headers.get("profile-update-interval")
        )),
    );

    if !status.is_success() {
        let body_preview = resp.text().await.unwrap_or_default();
        let err = format!(
            "HTTP status {status} from {}",
            url.split('?').next().unwrap_or(url)
        );
        logger.error(
            LogCategory::Sub,
            "Подписка отклонена сервером",
            &err,
            Some(body_preview.chars().take(240).collect()),
        );
        return Err(err);
    }

    let title = headers
        .get("profile-title")
        .and_then(|v| v.to_str().ok())
        .map(parse_profile_title);
    let user_info = headers
        .get("subscription-userinfo")
        .and_then(|v| v.to_str().ok())
        .and_then(parse_userinfo);
    let update_interval_hours = headers
        .get("profile-update-interval")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u32>().ok())
        .filter(|&h| h > 0);
    let support_url = headers
        .get("support-url")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let body = resp
        .text()
        .await
        .map_err(|e| format!("Ошибка чтения ответа подписки: {e}"))?;

    let mut parsed = parse_subscription_body(&body, Some(sub.id))?;
    parsed.title = title;
    parsed.user_info = user_info;
    parsed.update_interval_hours = update_interval_hours;
    parsed.support_url = support_url;

    logger.info(
        LogCategory::Sub,
        "Подписка обновлена",
        format!(
            "«{}»: {} серверов (формат: {}, пропущено: {})",
            parsed.title.as_deref().unwrap_or(&sub.name),
            parsed.servers.len(),
            parsed.format_detected,
            parsed.skipped_lines
        ),
        parsed.user_info.as_ref().map(|u| {
            format!(
                "Трафик: {} / {} МБ, expire: {:?}",
                u.used() / (1024 * 1024),
                u.total / (1024 * 1024),
                u.expire
            )
        }),
    );

    Ok(parsed)
}

pub fn parse_profile_title(raw: &str) -> String {
    let t = raw.trim();
    if let Some(b64) = t.strip_prefix("base64:") {
        if let Some(bytes) = decode_base64_flexible(b64) {
            if let Ok(s) = String::from_utf8(bytes) {
                return s.trim().to_string();
            }
        }
    }
    t.to_string()
}

pub fn parse_userinfo(raw: &str) -> Option<SubscriptionUserInfo> {
    let mut info = SubscriptionUserInfo::default();
    let mut found = false;
    for part in raw.split(';') {
        if let Some((k, v)) = part.trim().split_once('=') {
            let key = k.trim().to_lowercase();
            let val = v.trim();
            match key.as_str() {
                "upload" => {
                    if let Ok(n) = val.parse::<u64>() {
                        info.upload = n;
                        found = true;
                    }
                }
                "download" => {
                    if let Ok(n) = val.parse::<u64>() {
                        info.download = n;
                        found = true;
                    }
                }
                "total" => {
                    if let Ok(n) = val.parse::<u64>() {
                        info.total = n;
                        found = true;
                    }
                }
                "expire" => {
                    if let Ok(n) = val.parse::<i64>() {
                        if n > 0 {
                            info.expire = Some(n);
                        }
                        found = true;
                    }
                }
                _ => {}
            }
        }
    }
    found.then_some(info)
}

pub fn parse_subscription_body(body: &str, sub_id: Option<Uuid>) -> Result<SubscriptionFetchResult, String> {
    let trimmed = body.trim().trim_start_matches('\u{feff}');
    if trimmed.is_empty() {
        return Err("Сервер подписки вернул пустой ответ".into());
    }
    if trimmed.starts_with("happ://") {
        return Err("Сервер вернул зашифрованную ссылку happ://crypt".into());
    }

    // 1. JSON массив конфигов Xray / sing-box (как в подписках Happ / Remnawave / Marzban)
    if trimmed.starts_with('[') {
        if let Ok(arr) = serde_json::from_str::<Vec<Value>>(trimmed) {
            let mut servers = Vec::new();
            let mut skipped = 0;
            for (idx, item) in arr.into_iter().enumerate() {
                if let Some(p) = parse_json_profile(item, sub_id, idx) {
                    servers.push(p);
                } else {
                    skipped += 1;
                }
            }
            if !servers.is_empty() {
                return Ok(SubscriptionFetchResult {
                    title: None,
                    user_info: None,
                    update_interval_hours: None,
                    support_url: None,
                    servers,
                    skipped_lines: skipped,
                    format_detected: "JSON-массив".into(),
                });
            }
        }
    }

    // 2. Одиночный JSON конфиг
    if trimmed.starts_with('{') {
        if let Ok(obj) = serde_json::from_str::<Value>(trimmed) {
            if let Some(p) = parse_json_profile(obj, sub_id, 0) {
                return Ok(SubscriptionFetchResult {
                    title: None,
                    user_info: None,
                    update_interval_hours: None,
                    support_url: None,
                    servers: vec![p],
                    skipped_lines: 0,
                    format_detected: "JSON-конфиг".into(),
                });
            }
        }
    }

    // 3. Построчный URI-список либо base64-кодированный список
    let text = if has_proxy_scheme(trimmed) {
        trimmed.to_string()
    } else if let Some(decoded) = decode_base64_flexible(trimmed) {
        String::from_utf8(decoded).unwrap_or_else(|_| trimmed.to_string())
    } else {
        trimmed.to_string()
    };

    let format = if has_proxy_scheme(trimmed) {
        "URI-список".to_string()
    } else {
        "Base64 URI-список".to_string()
    };

    let mut servers = Vec::new();
    let mut skipped = 0usize;
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') || l.starts_with("//") {
            continue;
        }
        match parse_uri(l, sub_id) {
            Ok(p) => servers.push(p),
            Err(_) => skipped += 1,
        }
    }

    if servers.is_empty() {
        return Err("В ответе подписки не найдено ни одного поддерживаемого сервера".into());
    }

    Ok(SubscriptionFetchResult {
        title: None,
        user_info: None,
        update_interval_hours: None,
        support_url: None,
        servers,
        skipped_lines: skipped,
        format_detected: format,
    })
}

fn has_proxy_scheme(text: &str) -> bool {
    text.contains("vless://")
        || text.contains("vmess://")
        || text.contains("trojan://")
        || text.contains("ss://")
        || text.contains("hysteria2://")
        || text.contains("hy2://")
}

/// Разбирает JSON-конфиг Xray/sing-box из подписки (извлекая адрес/порт/протокол/имя для списка и пинга)
fn parse_json_profile(val: Value, sub_id: Option<Uuid>, idx: usize) -> Option<ServerProfile> {
    let remarks = val
        .get("remarks")
        .or_else(|| val.get("tag"))
        .or_else(|| val.get("name"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let outbounds = val.get("outbounds").and_then(|v| v.as_array())?;
    let proxy_out = outbounds.iter().find(|o| {
        let proto = o
            .get("protocol")
            .or_else(|| o.get("type"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_lowercase();
        !matches!(
            proto.as_str(),
            "freedom" | "blackhole" | "direct" | "block" | "dns" | "selector" | "urltest" | ""
        )
    })?;

    let proto_str = proxy_out
        .get("protocol")
        .or_else(|| proxy_out.get("type"))
        .and_then(|v| v.as_str())
        .unwrap_or("unknown")
        .to_lowercase();

    let (address, port, transport, security) = extract_json_endpoint(proxy_out, &proto_str);
    let name = remarks.unwrap_or_else(|| format!("Сервер #{} ({})", idx + 1, proto_str.to_uppercase()));

    Some(ServerProfile {
        id: Uuid::new_v4(),
        subscription_id: sub_id,
        name,
        custom_name: None,
        favorite: false,
        protocol: Protocol::RawJson,
        address,
        port,
        raw_uri: None,
        raw_json: Some(val),
        transport: if transport.is_empty() { proto_str } else { transport },
        security,
        uuid_or_pass: None,
        sni: None,
        host: None,
        path: None,
        fingerprint: None,
        public_key: None,
        short_id: None,
        flow: None,
        alpn: Vec::new(),
        service_name: None,
        cipher: None,
        alter_id: 0,
        obfs: None,
        obfs_password: None,
        insecure: false,
        core_override: None,
        last_tcp_ping_ms: None,
        last_url_ping_ms: None,
        last_ping_error: None,
    })
}

fn extract_json_endpoint(out: &Value, _proto: &str) -> (String, u16, String, String) {
    // sing-box style: server / server_port
    let mut address = out
        .get("server")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let mut port = out
        .get("server_port")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u16;

    // Xray vnext style
    if address.is_empty() {
        if let Some(first) = out
            .get("settings")
            .and_then(|s| s.get("vnext"))
            .and_then(|a| a.as_array())
            .and_then(|a| a.first())
        {
            address = first.get("address").and_then(|v| v.as_str()).unwrap_or("").to_string();
            port = first.get("port").and_then(|v| v.as_u64()).unwrap_or(0) as u16;
        }
    }
    // Xray servers style (trojan / ss)
    if address.is_empty() {
        if let Some(first) = out
            .get("settings")
            .and_then(|s| s.get("servers"))
            .and_then(|a| a.as_array())
            .and_then(|a| a.first())
        {
            address = first.get("address").and_then(|v| v.as_str()).unwrap_or("").to_string();
            port = first.get("port").and_then(|v| v.as_u64()).unwrap_or(0) as u16;
        }
    }
    // Xray direct address/port in settings (hysteria2 etc.)
    if address.is_empty() {
        if let Some(addr) = out.get("settings").and_then(|s| s.get("address")).and_then(|v| v.as_str()) {
            address = addr.to_string();
            port = out.get("settings").and_then(|s| s.get("port")).and_then(|v| v.as_u64()).unwrap_or(0) as u16;
        }
    }

    let transport = out
        .get("streamSettings")
        .and_then(|s| s.get("network"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_lowercase();
    let security = out
        .get("streamSettings")
        .and_then(|s| s.get("security"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_lowercase();

    (address, port, transport, security)
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;
    let b = bytes as f64;
    if b >= TB {
        format!("{:.2} ТБ", b / TB)
    } else if b >= GB {
        format!("{:.2} ГБ", b / GB)
    } else if b >= MB {
        format!("{:.1} МБ", b / MB)
    } else if b >= KB {
        format!("{:.0} КБ", b / KB)
    } else {
        format!("{bytes} Б")
    }
}

pub fn format_expire(ts: Option<i64>) -> String {
    let Some(t) = ts else {
        return "Бессрочная".into();
    };
    let date_str = chrono::DateTime::from_timestamp(t, 0)
        .map(|dt| {
            let local = dt.with_timezone(&chrono::Local);
            (
                local.format("%d.%m.%Y").to_string(),
                local.format("%d.%m %H:%M").to_string(),
            )
        });
    let now = Utc::now().timestamp();
    let diff = t - now;
    if diff <= 0 {
        return match date_str {
            Some((d, _)) => format!("Истекла ({d})"),
            None => "Истекла".into(),
        };
    }
    let days = diff / 86400;
    let rem_hours = (diff % 86400) / 3600;
    if days >= 7 {
        match date_str {
            Some((d, _)) => format!("Осталось {days} дн. (до {d})"),
            None => format!("Осталось {days} дн."),
        }
    } else if days >= 1 {
        let left = if rem_hours > 0 {
            format!("Осталось {days} дн. {rem_hours} ч.")
        } else {
            format!("Осталось {days} дн.")
        };
        match date_str {
            Some((d, _)) => format!("{left} (до {d})"),
            None => left,
        }
    } else {
        let hours = (diff / 3600).max(1);
        match date_str {
            Some((_, dt)) => format!("Осталось {hours} ч. (до {dt})"),
            None => format!("Осталось {hours} ч."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine;

    #[test]
    fn parses_userinfo_header() {
        let u = parse_userinfo("upload=1024; download=2048; total=102400; expire=1900000000").unwrap();
        assert_eq!(u.used(), 3072);
        assert_eq!(u.total, 102400);
        assert_eq!(u.expire, Some(1900000000));
    }

    #[test]
    fn formats_expire_clearly() {
        assert_eq!(format_expire(None), "Бессрочная");
        let past = Utc::now().timestamp() - 3600;
        assert!(format_expire(Some(past)).starts_with("Истекла"));
        let two_days = Utc::now().timestamp() + 2 * 86400 + 5 * 3600 + 60;
        let s = format_expire(Some(two_days));
        assert!(s.starts_with("Осталось 2 дн. 5 ч. (до "), "got: {s}");
    }

    #[test]
    fn parses_base64_profile_title() {
        let title = format!("base64:{}", STANDARD.encode("Мой VPN Бот"));
        assert_eq!(parse_profile_title(&title), "Мой VPN Бот");
    }

    #[test]
    fn parses_json_array_subscription() {
        let body = r#"[
          {
            "remarks": "Латвия Riga #NEW",
            "outbounds": [
              {
                "protocol": "vless",
                "settings": {"vnext": [{"address": "lv.example.com", "port": 443}]},
                "streamSettings": {"network": "tcp", "security": "reality"}
              }
            ]
          }
        ]"#;
        let res = parse_subscription_body(body, None).unwrap();
        assert_eq!(res.format_detected, "JSON-массив");
        assert_eq!(res.servers.len(), 1);
        assert_eq!(res.servers[0].name, "Латвия Riga #NEW");
        assert_eq!(res.servers[0].address, "lv.example.com");
        assert_eq!(res.servers[0].port, 443);
        assert_eq!(res.servers[0].security, "reality");
    }
}
