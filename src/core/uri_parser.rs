use std::collections::HashMap;

use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use url::Url;
use uuid::Uuid;

use crate::core::models::{Protocol, ServerProfile};

pub fn decode_base64_flexible(input: &str) -> Option<Vec<u8>> {
    let clean: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.is_empty() {
        return None;
    }
    STANDARD
        .decode(&clean)
        .or_else(|_| STANDARD_NO_PAD.decode(&clean))
        .or_else(|_| URL_SAFE.decode(&clean))
        .or_else(|_| URL_SAFE_NO_PAD.decode(&clean))
        .ok()
}

pub fn parse_uri(raw: &str, subscription_id: Option<Uuid>) -> Result<ServerProfile, String> {
    let trimmed = raw.trim();
    if trimmed.starts_with("vless://") {
        parse_vless(trimmed, subscription_id)
    } else if trimmed.starts_with("vmess://") {
        parse_vmess(trimmed, subscription_id)
    } else if trimmed.starts_with("trojan://") {
        parse_trojan(trimmed, subscription_id)
    } else if trimmed.starts_with("ss://") {
        parse_shadowsocks(trimmed, subscription_id)
    } else if trimmed.starts_with("hysteria2://") || trimmed.starts_with("hy2://") {
        parse_hysteria2(trimmed, subscription_id)
    } else if trimmed.starts_with("happ://") {
        Err("happ://crypt — зашифрованная проприетарная ссылка Happ".into())
    } else {
        Err(format!(
            "Неподдерживаемая схема ссылки: {}",
            trimmed.chars().take(24).collect::<String>()
        ))
    }
}

fn query_map(url: &Url) -> HashMap<String, String> {
    url.query_pairs()
        .map(|(k, v)| (k.to_lowercase(), v.into_owned()))
        .collect()
}

fn decode_fragment(url: &Url, fallback: &str) -> String {
    url.fragment()
        .and_then(|f| urlencoding_decode(f))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback.to_string())
}

pub fn urlencoding_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(b) = u8::from_str_radix(hex, 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8(out).ok()
}

fn clean_host(host: &str) -> String {
    host.trim_matches(|c| c == '[' || c == ']').to_string()
}

fn parse_alpn(val: Option<&String>) -> Vec<String> {
    val.map(|s| {
        s.split(',')
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect()
    })
    .unwrap_or_default()
}

fn parse_vless(raw: &str, subscription_id: Option<Uuid>) -> Result<ServerProfile, String> {
    let url = Url::parse(raw).map_err(|e| format!("Некорректная VLESS-ссылка: {e}"))?;
    let host = clean_host(url.host_str().ok_or("VLESS: отсутствует адрес сервера")?);
    let port = url.port().unwrap_or(443);
    let uuid = url.username().to_string();
    if uuid.is_empty() {
        return Err("VLESS: отсутствует UUID пользователя".into());
    }
    let q = query_map(&url);
    let transport = q.get("type").cloned().unwrap_or_else(|| "tcp".into()).to_lowercase();
    let security = q.get("security").cloned().unwrap_or_else(|| "none".into()).to_lowercase();
    let insecure = matches!(q.get("allowinsecure").map(|s| s.as_str()), Some("1" | "true"));
    let name = decode_fragment(&url, &format!("{host}:{port}"));

    Ok(ServerProfile {
        id: Uuid::new_v4(),
        subscription_id,
        name,
        custom_name: None,
        favorite: false,
        protocol: Protocol::Vless,
        address: host,
        port,
        raw_uri: Some(raw.to_string()),
        raw_json: None,
        transport,
        security,
        uuid_or_pass: Some(uuid),
        sni: q.get("sni").or_else(|| q.get("peer")).cloned().filter(|s| !s.is_empty()),
        host: q.get("host").cloned().filter(|s| !s.is_empty()),
        path: q.get("path").cloned().filter(|s| !s.is_empty()),
        fingerprint: q.get("fp").cloned().filter(|s| !s.is_empty()),
        public_key: q.get("pbk").cloned().filter(|s| !s.is_empty()),
        short_id: q.get("sid").cloned().filter(|s| !s.is_empty()),
        flow: q.get("flow").cloned().filter(|s| !s.is_empty()),
        alpn: parse_alpn(q.get("alpn")),
        service_name: q.get("servicename").cloned().filter(|s| !s.is_empty()),
        cipher: q.get("encryption").cloned().filter(|s| !s.is_empty()),
        alter_id: 0,
        obfs: None,
        obfs_password: None,
        insecure,
        core_override: None,
        last_tcp_ping_ms: None,
        last_url_ping_ms: None,
        last_ping_error: None,
    })
}

fn parse_vmess(raw: &str, subscription_id: Option<Uuid>) -> Result<ServerProfile, String> {
    let payload = raw.trim_start_matches("vmess://");
    let decoded = decode_base64_flexible(payload).ok_or("VMess: ошибка декодирования base64")?;
    let json: serde_json::Value =
        serde_json::from_slice(&decoded).map_err(|e| format!("VMess: некорректный JSON: {e}"))?;

    let address = json
        .get("add")
        .and_then(|v| v.as_str())
        .ok_or("VMess: отсутствует поле add")?
        .to_string();
    let port: u16 = match json.get("port") {
        Some(serde_json::Value::Number(n)) => n.as_u64().unwrap_or(443) as u16,
        Some(serde_json::Value::String(s)) => s.parse().unwrap_or(443),
        _ => 443,
    };
    let id = json.get("id").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    if id.is_empty() {
        return Err("VMess: отсутствует поле id".into());
    }
    let name = json
        .get("ps")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&address)
        .to_string();
    let transport = json
        .get("net")
        .and_then(|v| v.as_str())
        .unwrap_or("tcp")
        .to_lowercase();
    let security = json
        .get("tls")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("none")
        .to_lowercase();
    let alter_id = match json.get("aid") {
        Some(serde_json::Value::Number(n)) => n.as_u64().unwrap_or(0) as u32,
        Some(serde_json::Value::String(s)) => s.parse().unwrap_or(0),
        _ => 0,
    };
    let alpn = json
        .get("alpn")
        .and_then(|v| v.as_str())
        .map(|s| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect())
        .unwrap_or_default();

    Ok(ServerProfile {
        id: Uuid::new_v4(),
        subscription_id,
        name,
        custom_name: None,
        favorite: false,
        protocol: Protocol::Vmess,
        address,
        port,
        raw_uri: Some(raw.to_string()),
        raw_json: None,
        transport,
        security,
        uuid_or_pass: Some(id),
        sni: json.get("sni").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(String::from),
        host: json.get("host").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(String::from),
        path: json.get("path").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(String::from),
        fingerprint: json.get("fp").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(String::from),
        public_key: None,
        short_id: None,
        flow: None,
        alpn,
        service_name: json.get("path").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(String::from),
        cipher: json.get("scy").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(String::from),
        alter_id,
        obfs: None,
        obfs_password: None,
        insecure: false,
        core_override: None,
        last_tcp_ping_ms: None,
        last_url_ping_ms: None,
        last_ping_error: None,
    })
}

fn parse_trojan(raw: &str, subscription_id: Option<Uuid>) -> Result<ServerProfile, String> {
    let url = Url::parse(raw).map_err(|e| format!("Некорректная Trojan-ссылка: {e}"))?;
    let host = clean_host(url.host_str().ok_or("Trojan: отсутствует адрес сервера")?);
    let port = url.port().unwrap_or(443);
    let pass = urlencoding_decode(url.username()).unwrap_or_else(|| url.username().to_string());
    if pass.is_empty() {
        return Err("Trojan: отсутствует пароль".into());
    }
    let q = query_map(&url);
    let transport = q.get("type").cloned().unwrap_or_else(|| "tcp".into()).to_lowercase();
    let security = q.get("security").cloned().unwrap_or_else(|| "tls".into()).to_lowercase();
    let insecure = matches!(q.get("allowinsecure").map(|s| s.as_str()), Some("1" | "true"));
    let name = decode_fragment(&url, &format!("{host}:{port}"));

    Ok(ServerProfile {
        id: Uuid::new_v4(),
        subscription_id,
        name,
        custom_name: None,
        favorite: false,
        protocol: Protocol::Trojan,
        address: host,
        port,
        raw_uri: Some(raw.to_string()),
        raw_json: None,
        transport,
        security,
        uuid_or_pass: Some(pass),
        sni: q.get("sni").or_else(|| q.get("peer")).cloned().filter(|s| !s.is_empty()),
        host: q.get("host").cloned().filter(|s| !s.is_empty()),
        path: q.get("path").cloned().filter(|s| !s.is_empty()),
        fingerprint: q.get("fp").cloned().filter(|s| !s.is_empty()),
        public_key: q.get("pbk").cloned().filter(|s| !s.is_empty()),
        short_id: q.get("sid").cloned().filter(|s| !s.is_empty()),
        flow: q.get("flow").cloned().filter(|s| !s.is_empty()),
        alpn: parse_alpn(q.get("alpn")),
        service_name: q.get("servicename").cloned().filter(|s| !s.is_empty()),
        cipher: None,
        alter_id: 0,
        obfs: None,
        obfs_password: None,
        insecure,
        core_override: None,
        last_tcp_ping_ms: None,
        last_url_ping_ms: None,
        last_ping_error: None,
    })
}

fn parse_shadowsocks(raw: &str, subscription_id: Option<Uuid>) -> Result<ServerProfile, String> {
    let rest = raw.trim_start_matches("ss://");
    let (main, frag) = match rest.split_once('#') {
        Some((m, f)) => (m, urlencoding_decode(f).unwrap_or_else(|| f.to_string())),
        None => (rest, String::new()),
    };
    let main_no_query = main.split('?').next().unwrap_or(main);

    let (method, password, host, port) = if let Some((userinfo_b64, hostport)) = main_no_query.split_once('@') {
        let userinfo = if userinfo_b64.contains(':') {
            urlencoding_decode(userinfo_b64).unwrap_or_else(|| userinfo_b64.to_string())
        } else {
            decode_base64_flexible(userinfo_b64)
                .and_then(|b| String::from_utf8(b).ok())
                .ok_or("SS: не удалось декодировать method:password")?
        };
        let (m, p) = userinfo.split_once(':').ok_or("SS: неверный формат method:password")?;
        let (h, po) = split_host_port(hostport)?;
        (m.to_string(), p.to_string(), h, po)
    } else {
        let decoded = decode_base64_flexible(main_no_query)
            .and_then(|b| String::from_utf8(b).ok())
            .ok_or("SS: не удалось декодировать base64")?;
        let (userinfo, hostport) = decoded.split_once('@').ok_or("SS: отсутствует @ в ссылке")?;
        let (m, p) = userinfo.split_once(':').ok_or("SS: неверный формат method:password")?;
        let (h, po) = split_host_port(hostport)?;
        (m.to_string(), p.to_string(), h, po)
    };

    let name = if frag.trim().is_empty() {
        format!("{host}:{port}")
    } else {
        frag.trim().to_string()
    };

    Ok(ServerProfile {
        id: Uuid::new_v4(),
        subscription_id,
        name,
        custom_name: None,
        favorite: false,
        protocol: Protocol::Shadowsocks,
        address: host,
        port,
        raw_uri: Some(raw.to_string()),
        raw_json: None,
        transport: "tcp".into(),
        security: "none".into(),
        uuid_or_pass: Some(password),
        sni: None,
        host: None,
        path: None,
        fingerprint: None,
        public_key: None,
        short_id: None,
        flow: None,
        alpn: Vec::new(),
        service_name: None,
        cipher: Some(method),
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

fn parse_hysteria2(raw: &str, subscription_id: Option<Uuid>) -> Result<ServerProfile, String> {
    let normalized = if raw.starts_with("hy2://") {
        raw.replacen("hy2://", "hysteria2://", 1)
    } else {
        raw.to_string()
    };
    let url = Url::parse(&normalized).map_err(|e| format!("Некорректная Hysteria2-ссылка: {e}"))?;
    let host = clean_host(url.host_str().ok_or("Hysteria2: отсутствует адрес сервера")?);
    let port = url.port().unwrap_or(443);
    let password = if let Some(p) = url.password() {
        format!("{}:{p}", url.username())
    } else {
        urlencoding_decode(url.username()).unwrap_or_else(|| url.username().to_string())
    };
    let q = query_map(&url);
    let insecure = matches!(q.get("insecure").map(|s| s.as_str()), Some("1" | "true"));
    let name = decode_fragment(&url, &format!("{host}:{port}"));

    Ok(ServerProfile {
        id: Uuid::new_v4(),
        subscription_id,
        name,
        custom_name: None,
        favorite: false,
        protocol: Protocol::Hysteria2,
        address: host,
        port,
        raw_uri: Some(raw.to_string()),
        raw_json: None,
        transport: "quic".into(),
        security: "tls".into(),
        uuid_or_pass: Some(password),
        sni: q.get("sni").cloned().filter(|s| !s.is_empty()),
        host: None,
        path: None,
        fingerprint: None,
        public_key: None,
        short_id: None,
        flow: None,
        alpn: parse_alpn(q.get("alpn")),
        service_name: None,
        cipher: None,
        alter_id: 0,
        obfs: q.get("obfs").cloned().filter(|s| !s.is_empty()),
        obfs_password: q.get("obfs-password").cloned().filter(|s| !s.is_empty()),
        insecure,
        core_override: None,
        last_tcp_ping_ms: None,
        last_url_ping_ms: None,
        last_ping_error: None,
    })
}

fn split_host_port(hp: &str) -> Result<(String, u16), String> {
    if let Some(rest) = hp.strip_prefix('[') {
        let (host, port_part) = rest.split_once("]:").ok_or("Неверный IPv6-адрес")?;
        let port = port_part.parse::<u16>().map_err(|_| "Неверный порт")?;
        Ok((host.to_string(), port))
    } else {
        let (host, port_part) = hp.rsplit_once(':').ok_or("Отсутствует порт")?;
        let port = port_part.parse::<u16>().map_err(|_| "Неверный порт")?;
        Ok((host.to_string(), port))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vless_reality() {
        let uri = "vless://11111111-2222-3333-4444-555555555555@example.com:443?encryption=none&flow=xtls-rprx-vision&security=reality&sni=google.com&fp=chrome&pbk=PUBKEY&sid=abcd&type=tcp#%D0%9B%D0%B0%D1%82%D0%B2%D0%B8%D1%8F%20Riga";
        let p = parse_uri(uri, None).unwrap();
        assert_eq!(p.protocol, Protocol::Vless);
        assert_eq!(p.address, "example.com");
        assert_eq!(p.port, 443);
        assert_eq!(p.security, "reality");
        assert_eq!(p.sni.as_deref(), Some("google.com"));
        assert_eq!(p.public_key.as_deref(), Some("PUBKEY"));
        assert_eq!(p.short_id.as_deref(), Some("abcd"));
        assert_eq!(p.name, "Латвия Riga");
    }

    #[test]
    fn parses_hysteria2() {
        let uri = "hy2://secretpass@hy.example.org:8443?sni=hy.example.org&insecure=1&obfs=salamander&obfs-password=obfpw#Oslo%20Hy2";
        let p = parse_uri(uri, None).unwrap();
        assert_eq!(p.protocol, Protocol::Hysteria2);
        assert_eq!(p.port, 8443);
        assert!(p.insecure);
        assert_eq!(p.obfs.as_deref(), Some("salamander"));
        assert_eq!(p.name, "Oslo Hy2");
    }

    #[test]
    fn parses_shadowsocks_sip002() {
        let userinfo = STANDARD_NO_PAD.encode("aes-256-gcm:mypass");
        let uri = format!("ss://{userinfo}@1.2.3.4:8388#DE%20Fast");
        let p = parse_uri(&uri, None).unwrap();
        assert_eq!(p.protocol, Protocol::Shadowsocks);
        assert_eq!(p.cipher.as_deref(), Some("aes-256-gcm"));
        assert_eq!(p.uuid_or_pass.as_deref(), Some("mypass"));
        assert_eq!(p.name, "DE Fast");
    }

    #[test]
    fn parses_vmess_base64() {
        let json = r#"{"v":"2","ps":"NL VMess","add":"nl.example.com","port":"443","id":"11111111-2222-3333-4444-555555555555","aid":"0","net":"ws","host":"nl.example.com","path":"/ws","tls":"tls"}"#;
        let uri = format!("vmess://{}", STANDARD_NO_PAD.encode(json));
        let p = parse_uri(&uri, None).unwrap();
        assert_eq!(p.protocol, Protocol::Vmess);
        assert_eq!(p.transport, "ws");
        assert_eq!(p.path.as_deref(), Some("/ws"));
        assert_eq!(p.name, "NL VMess");
    }
}
