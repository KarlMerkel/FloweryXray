use std::time::Duration;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpGeoInfo {
    pub ip: String,
    pub country: String,
    pub country_code: Option<[u8; 2]>,
}

/// Узнаёт внешний IP и страну (напрямую или через локальный SOCKS5-порт VPN).
pub async fn fetch_ip_geo(socks_port: Option<u16>) -> Result<IpGeoInfo, String> {
    let mut builder = reqwest::Client::builder().timeout(Duration::from_secs(6));
    if let Some(port) = socks_port {
        let proxy = reqwest::Proxy::all(format!("socks5h://127.0.0.1:{port}"))
            .map_err(|e| format!("Ошибка прокси: {e}"))?;
        builder = builder.proxy(proxy);
    }
    let client = builder
        .build()
        .map_err(|e| format!("Ошибка HTTP-клиента: {e}"))?;

    // 1. ipwho.is (HTTPS, без ключа, возвращает IP + страну + ISO код)
    if let Ok(resp) = client.get("https://ipwho.is/").send().await {
        if let Ok(val) = resp.json::<serde_json::Value>().await {
            if val.get("success").and_then(|v| v.as_bool()).unwrap_or(false) {
                if let Some(ip) = val.get("ip").and_then(|v| v.as_str()) {
                    let country = val
                        .get("country")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let code = val
                        .get("country_code")
                        .and_then(|v| v.as_str())
                        .and_then(parse_iso2);
                    return Ok(IpGeoInfo {
                        ip: ip.to_string(),
                        country,
                        country_code: code,
                    });
                }
            }
        }
    }

    // 2. Fallback: ip-api.com
    if let Ok(resp) = client
        .get("http://ip-api.com/json/?fields=status,query,country,countryCode")
        .send()
        .await
    {
        if let Ok(val) = resp.json::<serde_json::Value>().await {
            if val.get("status").and_then(|v| v.as_str()) == Some("success") {
                if let Some(ip) = val.get("query").and_then(|v| v.as_str()) {
                    let country = val
                        .get("country")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let code = val
                        .get("countryCode")
                        .and_then(|v| v.as_str())
                        .and_then(parse_iso2);
                    return Ok(IpGeoInfo {
                        ip: ip.to_string(),
                        country,
                        country_code: code,
                    });
                }
            }
        }
    }

    // 3. Минимальный fallback: api.ipify.org
    let resp = client
        .get("https://api.ipify.org")
        .send()
        .await
        .map_err(|e| format!("Не удалось определить IP: {e}"))?;
    let ip = resp
        .text()
        .await
        .map_err(|e| format!("Ошибка чтения IP: {e}"))?
        .trim()
        .to_string();
    if ip.is_empty() {
        return Err("Пустой ответ при определении IP".into());
    }
    Ok(IpGeoInfo {
        ip,
        country: String::new(),
        country_code: None,
    })
}

fn parse_iso2(s: &str) -> Option<[u8; 2]> {
    let bytes = s.trim().to_ascii_uppercase().into_bytes();
    if bytes.len() == 2 && bytes[0].is_ascii_uppercase() && bytes[1].is_ascii_uppercase() {
        Some([bytes[0], bytes[1]])
    } else {
        None
    }
}
