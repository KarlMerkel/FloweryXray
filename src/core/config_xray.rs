use serde_json::{json, Value};

use crate::core::models::{
    AppPaths, AppSettings, Protocol, RoutingPreset, RuleAction, ServerProfile, TunnelMode,
};

pub fn build_xray_config(
    server: &ServerProfile,
    settings: &AppSettings,
    paths: &AppPaths,
    mode_override: Option<TunnelMode>,
    socks_port_override: Option<u16>,
    http_port_override: Option<u16>,
) -> Result<Value, String> {
    let mode = mode_override.unwrap_or(settings.tunnel_mode);
    let socks_port = socks_port_override.unwrap_or(settings.socks_port);
    let http_port = http_port_override.unwrap_or(settings.http_port);
    let has_geo = paths.geoip_dat().exists() && paths.geosite_dat().exists();

    let mut inbounds = vec![
        json!({
            "tag": "socks-in",
            "port": socks_port,
            "listen": "127.0.0.1",
            "protocol": "socks",
            "settings": { "auth": "noauth", "udp": true },
            "sniffing": { "enabled": true, "destOverride": ["http", "tls", "quic"], "routeOnly": true }
        }),
        json!({
            "tag": "http-in",
            "port": http_port,
            "listen": "127.0.0.1",
            "protocol": "http",
            "settings": {},
            "sniffing": { "enabled": true, "destOverride": ["http", "tls"], "routeOnly": true }
        }),
    ];

    if mode == TunnelMode::TunNative {
        inbounds.push(json!({
            "tag": "tun-in",
            "protocol": "tun",
            "settings": {
                "name": settings.tun_interface_name,
                "mtu": settings.mtu,
                "gateway": ["172.19.0.1/30"],
                "dns": ["1.1.1.1", "8.8.8.8"],
                "autoSystemRoutingTable": ["0.0.0.0/0"],
                "autoOutboundsInterface": "auto"
            },
            "sniffing": { "enabled": true, "destOverride": ["http", "tls", "quic"], "routeOnly": true }
        }));
    }

    // Если это полный JSON-конфиг Xray из подписки (Telegram-бота) —
    // СОХРАНЯЕМ все его outbounds, burstObservatory, balancers, dns, fragment/finalmask и routing!
    // Меняем только log/inbounds и аккуратно добавляем пользовательские правила.
    if server.protocol == Protocol::RawJson {
        if let Some(full) = build_from_full_xray_raw(server, settings, inbounds.clone(), has_geo)? {
            return Ok(full);
        }
    }

    let proxy_outbound = if server.protocol == Protocol::RawJson {
        extract_xray_outbound(server)?
    } else {
        build_xray_outbound(server, settings.allow_insecure_default)?
    };

    let outbounds = vec![
        proxy_outbound,
        json!({
            "tag": "direct",
            "protocol": "freedom",
            "settings": {},
            "streamSettings": { "sockopt": { "domainStrategy": "UseIPv4" } }
        }),
        json!({ "tag": "block", "protocol": "blackhole", "settings": {} }),
    ];

    let mut rules = build_user_rules(settings, has_geo, "proxy", "direct", "block");

    match settings.routing_preset {
        RoutingPreset::AllVpn => {}
        RoutingPreset::BypassRuLan => {
            if has_geo {
                rules.push(json!({ "type": "field", "domain": ["geosite:category-ru", "domain:.ru", "domain:.su", "domain:.xn--p1ai"], "outboundTag": "direct" }));
                rules.push(json!({ "type": "field", "ip": ["geoip:ru"], "outboundTag": "direct" }));
            } else {
                rules.push(json!({ "type": "field", "domain": ["domain:.ru", "domain:.su", "domain:.xn--p1ai"], "outboundTag": "direct" }));
            }
        }
        RoutingPreset::ProxyListOnly => {
            rules.push(json!({ "type": "field", "network": "tcp,udp", "outboundTag": "direct" }));
        }
    }

    // Не используем DoH через proxy по умолчанию (вызывает DNS-deadlock на старте).
    // Для AsIs-маршрутизации домены резолвятся на стороне удалённого сервера.
    let mut dns_servers = vec![json!(settings.dns_direct)];
    if !settings.dns_remote.starts_with("https://") {
        dns_servers.insert(0, json!(settings.dns_remote));
    } else {
        dns_servers.push(json!("8.8.8.8"));
    }

    Ok(json!({
        "log": { "loglevel": "warning", "access": "none" },
        "dns": { "servers": dns_servers },
        "inbounds": inbounds,
        "outbounds": outbounds,
        "routing": {
            "domainStrategy": "AsIs",
            "rules": rules
        }
    }))
}

/// Сохраняет полный граф outbounds/balancers/burstObservatory/dns/finalmask из подписки TG-бота.
fn build_from_full_xray_raw(
    server: &ServerProfile,
    settings: &AppSettings,
    inbounds: Vec<Value>,
    has_geo: bool,
) -> Result<Option<Value>, String> {
    let Some(raw) = server.raw_json.as_ref() else {
        return Ok(None);
    };
    let Some(outbounds) = raw.get("outbounds").and_then(|v| v.as_array()) else {
        return Ok(None);
    };
    // Проверяем, что это именно Xray-формат (есть поле protocol), а не sing-box
    let is_xray = outbounds.iter().any(|o| o.get("protocol").is_some());
    if !is_xray {
        return Ok(None);
    }

    let mut cfg = raw.clone();
    let Some(obj) = cfg.as_object_mut() else {
        return Ok(None);
    };

    // Удаляем мета-поля подписки, чтобы не мешали валидации
    obj.remove("remarks");

    // 1. Глушим access-лог, чтобы Windows LLMNR/multicast не забивал лог 20 000 строками
    obj.insert("log".into(), json!({ "loglevel": "warning", "access": "none" }));

    // 2. Подставляем наши локальные inbounds (SOCKS, HTTP, и при TUN — tun-in)
    obj.insert("inbounds".into(), Value::Array(inbounds));

    // 3. Гарантируем наличие direct / block outbounds и мигрируем deprecated freedom.domainStrategy
    let mut proxy_tag = "proxy".to_string();
    let mut has_direct = false;
    let mut has_block = false;
    if let Some(obs) = obj.get_mut("outbounds").and_then(|v| v.as_array_mut()) {
        for o in obs.iter_mut() {
            let proto = o.get("protocol").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
            let tag = o.get("tag").and_then(|v| v.as_str()).unwrap_or("");
            if proto == "freedom" || tag == "direct" {
                has_direct = true;
                if let Some(om) = o.as_object_mut() {
                    if let Some(ds) = om
                        .get_mut("settings")
                        .and_then(|s| s.as_object_mut())
                        .and_then(|s| s.remove("domainStrategy"))
                    {
                        om.entry("streamSettings".to_string())
                            .or_insert_with(|| json!({}))
                            .as_object_mut()
                            .map(|ss| {
                                ss.entry("sockopt".to_string())
                                    .or_insert_with(|| json!({}))
                                    .as_object_mut()
                                    .map(|so| so.insert("domainStrategy".into(), ds));
                            });
                    }
                }
            } else if proto == "blackhole" || tag == "block" {
                has_block = true;
            } else if proxy_tag == "proxy" && !tag.is_empty() && proto != "dns" && proto != "loopback" {
                proxy_tag = tag.to_string();
            }
        }
        if !has_direct {
            obs.push(json!({
                "tag": "direct",
                "protocol": "freedom",
                "settings": {},
                "streamSettings": { "sockopt": { "domainStrategy": "UseIPv4" } }
            }));
        }
        if !has_block {
            obs.push(json!({ "tag": "block", "protocol": "blackhole", "settings": {} }));
        }
    }

    // 3.5. Лечим типовые причины deadlock/обрыва в JSON-подписках:
    //      - DoH https://... в dns.servers (заменяем на обычный IP DNS, не трогая localhost/RU-список)
    //      - burstObservatory.pingConfig.connectivity (убираем проверку gosuslugi.ru, кладущую балансировщик)
    sanitize_raw_xray_dns(obj);
    sanitize_raw_xray_observatory(obj);

    // 4. Аккуратно добавляем пользовательские правила + защиту от multicast-петли в начало routing.rules,
    // не ломая balancers и burstObservatory подписки.
    // Если подписка уже содержит встроенный список RU-доменов/IP, не грузим лишние 27 МБ geoip/geosite.
    let mut prepend_rules = build_user_rules(settings, has_geo, &proxy_tag, "direct", "block");
    let raw_has_ru_rules = obj
        .get("routing")
        .and_then(|r| r.get("rules"))
        .and_then(|v| v.as_array())
        .is_some_and(|arr| {
            arr.iter().any(|rule| {
                let s = rule.to_string();
                s.contains("avito.ru") || s.contains("gosuslugi.ru") || s.contains("geoip:ru")
            })
        });
    if settings.routing_preset == RoutingPreset::BypassRuLan && !raw_has_ru_rules {
        if has_geo {
            prepend_rules.push(json!({ "type": "field", "domain": ["geosite:category-ru", "domain:.ru", "domain:.su", "domain:.xn--p1ai"], "outboundTag": "direct" }));
            prepend_rules.push(json!({ "type": "field", "ip": ["geoip:ru"], "outboundTag": "direct" }));
        } else {
            prepend_rules.push(json!({ "type": "field", "domain": ["domain:.ru", "domain:.su", "domain:.xn--p1ai"], "outboundTag": "direct" }));
        }
    }

    let routing = obj.entry("routing".to_string()).or_insert_with(|| json!({ "rules": [] }));
    if let Some(rm) = routing.as_object_mut() {
        let existing_rules = rm
            .get("rules")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        prepend_rules.extend(existing_rules);
        rm.insert("rules".into(), Value::Array(prepend_rules));
    }

    Ok(Some(cfg))
}

fn map_doh_to_ip(addr: &str) -> Option<&'static str> {
    if !addr.starts_with("https://") || addr.starts_with("https+local://") {
        return None;
    }
    if addr.contains("8.8.8.8") {
        Some("8.8.8.8")
    } else {
        Some("1.1.1.1")
    }
}

fn sanitize_raw_xray_dns(obj: &mut serde_json::Map<String, Value>) {
    let Some(servers) = obj
        .get_mut("dns")
        .and_then(|d| d.get_mut("servers"))
        .and_then(|s| s.as_array_mut())
    else {
        return;
    };

    let mut seen_strings = std::collections::HashSet::new();
    let mut cleaned = Vec::with_capacity(servers.len());
    for mut item in servers.drain(..) {
        match &mut item {
            Value::String(s) => {
                if let Some(ip) = map_doh_to_ip(s) {
                    *s = ip.to_string();
                }
                if seen_strings.insert(s.clone()) {
                    cleaned.push(item);
                }
            }
            Value::Object(m) => {
                if let Some(addr) = m.get_mut("address").and_then(|v| v.as_str()).map(str::to_string) {
                    if let Some(ip) = map_doh_to_ip(&addr) {
                        m.insert("address".into(), json!(ip));
                    }
                }
                cleaned.push(item);
            }
            _ => cleaned.push(item),
        }
    }
    *servers = cleaned;
}

fn sanitize_raw_xray_observatory(obj: &mut serde_json::Map<String, Value>) {
    if let Some(ping_cfg) = obj
        .get_mut("burstObservatory")
        .and_then(|b| b.get_mut("pingConfig"))
        .and_then(|p| p.as_object_mut())
    {
        ping_cfg.remove("connectivity");
    }
}

fn build_user_rules(
    settings: &AppSettings,
    has_geo: bool,
    proxy_tag: &str,
    direct_tag: &str,
    block_tag: &str,
) -> Vec<Value> {
    // Заглушаем Windows multicast/LLMNR/mDNS и обходим LAN через встроенные CIDR (без загрузки 16 МБ geoip.dat!)
    let mut rules = vec![
        json!({
            "type": "field",
            "ip": ["224.0.0.0/4", "ff00::/8", "fe80::/10"],
            "outboundTag": block_tag
        }),
        json!({
            "type": "field",
            "ip": ["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "127.0.0.0/8", "169.254.0.0/16"],
            "outboundTag": direct_tag
        }),
    ];

    for r in settings
        .custom_rules
        .iter()
        .filter(|r| r.enabled && !r.pattern.trim().is_empty())
    {
        let tag = match r.action {
            RuleAction::Direct => direct_tag,
            RuleAction::Proxy => proxy_tag,
            RuleAction::Block => block_tag,
        };
        let p = r.pattern.trim();
        if p.starts_with("ip:") || p.parse::<std::net::IpAddr>().is_ok() || p.contains('/') {
            let ip = p.strip_prefix("ip:").unwrap_or(p);
            rules.push(json!({ "type": "field", "ip": [ip], "outboundTag": tag }));
        } else {
            let dom = if p.starts_with("domain:")
                || p.starts_with("full:")
                || p.starts_with("geosite:")
                || p.starts_with("keyword:")
            {
                p.to_string()
            } else {
                format!("domain:{p}")
            };
            if dom.starts_with("geosite:") && !has_geo {
                continue;
            }
            rules.push(json!({ "type": "field", "domain": [dom], "outboundTag": tag }));
        }
    }

    rules
}

fn extract_xray_outbound(server: &ServerProfile) -> Result<Value, String> {
    let raw = server
        .raw_json
        .as_ref()
        .ok_or("У JSON-сервера отсутствует содержимое конфигурации")?;
    let outbounds = raw
        .get("outbounds")
        .and_then(|v| v.as_array())
        .ok_or("В JSON-конфиге отсутствует секция outbounds")?;
    let mut found = outbounds
        .iter()
        .find(|o| {
            let proto = o.get("protocol").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
            !matches!(proto.as_str(), "freedom" | "blackhole" | "dns" | "loopback" | "")
        })
        .cloned()
        .ok_or("В JSON-конфиге Xray не найден прокси-outbound (возможно, это конфиг sing-box — переключи ядро)")?;
    if let Some(obj) = found.as_object_mut() {
        obj.insert("tag".into(), json!("proxy"));
    }
    Ok(found)
}

pub fn build_xray_outbound(server: &ServerProfile, allow_insecure_default: bool) -> Result<Value, String> {
    let allow_insecure = server.insecure || allow_insecure_default;
    let stream = build_xray_stream(server, allow_insecure);

    match server.protocol {
        Protocol::Vless => {
            let uuid = server.uuid_or_pass.clone().unwrap_or_default();
            let mut user = json!({
                "id": uuid,
                "encryption": server.cipher.clone().unwrap_or_else(|| "none".into())
            });
            if let Some(flow) = &server.flow {
                user["flow"] = json!(flow);
            }
            Ok(json!({
                "tag": "proxy",
                "protocol": "vless",
                "settings": {
                    "vnext": [{
                        "address": server.address,
                        "port": server.port,
                        "users": [user]
                    }]
                },
                "streamSettings": stream
            }))
        }
        Protocol::Vmess => {
            let uuid = server.uuid_or_pass.clone().unwrap_or_default();
            Ok(json!({
                "tag": "proxy",
                "protocol": "vmess",
                "settings": {
                    "vnext": [{
                        "address": server.address,
                        "port": server.port,
                        "users": [{
                            "id": uuid,
                            "alterId": server.alter_id,
                            "security": server.cipher.clone().unwrap_or_else(|| "auto".into())
                        }]
                    }]
                },
                "streamSettings": stream
            }))
        }
        Protocol::Trojan => {
            let pass = server.uuid_or_pass.clone().unwrap_or_default();
            Ok(json!({
                "tag": "proxy",
                "protocol": "trojan",
                "settings": {
                    "servers": [{
                        "address": server.address,
                        "port": server.port,
                        "password": pass
                    }]
                },
                "streamSettings": stream
            }))
        }
        Protocol::Shadowsocks => {
            let pass = server.uuid_or_pass.clone().unwrap_or_default();
            let method = server.cipher.clone().unwrap_or_else(|| "aes-256-gcm".into());
            Ok(json!({
                "tag": "proxy",
                "protocol": "shadowsocks",
                "settings": {
                    "servers": [{
                        "address": server.address,
                        "port": server.port,
                        "method": method,
                        "password": pass
                    }]
                }
            }))
        }
        Protocol::Hysteria2 => {
            let pass = server.uuid_or_pass.clone().unwrap_or_default();
            Ok(json!({
                "tag": "proxy",
                "protocol": "hysteria",
                "settings": {
                    "version": 2,
                    "address": server.address,
                    "port": server.port
                },
                "streamSettings": {
                    "network": "hysteria",
                    "security": "tls",
                    "tlsSettings": {
                        "serverName": server.sni.clone().unwrap_or_else(|| server.address.clone()),
                        "allowInsecure": allow_insecure,
                        "alpn": if server.alpn.is_empty() { vec!["h3".into()] } else { server.alpn.clone() }
                    },
                    "hysteriaSettings": {
                        "version": 2,
                        "auth": pass
                    }
                }
            }))
        }
        Protocol::RawJson => extract_xray_outbound(server),
    }
}

fn build_xray_stream(server: &ServerProfile, allow_insecure: bool) -> Value {
    let mut s = json!({
        "network": if server.transport.is_empty() { "tcp" } else { server.transport.as_str() },
        "security": if server.security.is_empty() { "none" } else { server.security.as_str() }
    });

    match server.security.as_str() {
        "reality" => {
            s["realitySettings"] = json!({
                "show": false,
                "fingerprint": server.fingerprint.clone().unwrap_or_else(|| "chrome".into()),
                "serverName": server.sni.clone().unwrap_or_else(|| server.address.clone()),
                "publicKey": server.public_key.clone().unwrap_or_default(),
                "shortId": server.short_id.clone().unwrap_or_default(),
                "spiderX": "/"
            });
        }
        "tls" => {
            let mut tls = json!({
                "serverName": server.sni.clone().or_else(|| server.host.clone()).unwrap_or_else(|| server.address.clone()),
                "allowInsecure": allow_insecure,
                "fingerprint": server.fingerprint.clone().unwrap_or_else(|| "chrome".into())
            });
            if !server.alpn.is_empty() {
                tls["alpn"] = json!(server.alpn);
            }
            s["tlsSettings"] = tls;
        }
        _ => {}
    }

    match server.transport.as_str() {
        "ws" => {
            let mut headers = serde_json::Map::new();
            if let Some(h) = &server.host {
                headers.insert("Host".into(), json!(h));
            }
            s["wsSettings"] = json!({
                "path": server.path.clone().unwrap_or_else(|| "/".into()),
                "headers": headers
            });
        }
        "grpc" => {
            s["grpcSettings"] = json!({
                "serviceName": server.service_name.clone().or_else(|| server.path.clone()).unwrap_or_default(),
                "multiMode": false
            });
        }
        "httpupgrade" => {
            s["httpupgradeSettings"] = json!({
                "path": server.path.clone().unwrap_or_else(|| "/".into()),
                "host": server.host.clone().unwrap_or_else(|| server.address.clone())
            });
        }
        "xhttp" | "splithttp" => {
            s["xhttpSettings"] = json!({
                "path": server.path.clone().unwrap_or_else(|| "/".into()),
                "host": server.host.clone().unwrap_or_else(|| server.address.clone())
            });
        }
        _ => {}
    }

    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::models::CoreKind;
    use uuid::Uuid;

    #[test]
    fn raw_xray_sanitizes_doh_and_burst_connectivity() {
        let raw = json!({
            "inbounds": [],
            "outbounds": [
                { "tag": "va", "protocol": "vless", "settings": {} },
                { "tag": "direct", "protocol": "freedom", "settings": {} },
                { "tag": "block", "protocol": "blackhole", "settings": {} }
            ],
            "dns": {
                "servers": [
                    { "address": "localhost", "domains": ["domain:avito.ru"], "skipFallback": true },
                    { "address": "https://1.1.1.1/dns-query" },
                    { "address": "https://8.8.8.8/dns-query" },
                    "https://1.1.1.1/dns-query",
                    "1.1.1.1",
                    "localhost"
                ]
            },
            "burstObservatory": {
                "subjectSelector": ["va"],
                "pingConfig": {
                    "connectivity": "https://gosuslugi.ru",
                    "destination": "http://www.gstatic.com/generate_204",
                    "interval": "1m"
                }
            },
            "routing": {
                "domainStrategy": "IPIfNonMatch",
                "balancers": [{ "tag": "bal_a", "selector": ["va"] }],
                "rules": []
            }
        });

        let srv = ServerProfile {
            id: Uuid::new_v4(),
            subscription_id: None,
            name: "TestRaw".into(),
            custom_name: None,
            favorite: false,
            protocol: Protocol::RawJson,
            address: "1.2.3.4".into(),
            port: 443,
            raw_uri: None,
            raw_json: Some(raw),
            transport: "tcp".into(),
            security: "reality".into(),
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
            core_override: Some(CoreKind::Xray),
            last_tcp_ping_ms: None,
            last_url_ping_ms: None,
            last_ping_error: None,
        };
        let settings = AppSettings::default();
        let paths = AppPaths::resolve();
        let built = build_xray_config(&srv, &settings, &paths, None, None, None).unwrap();

        let servers = built["dns"]["servers"].as_array().unwrap();
        assert_eq!(servers[0]["address"], "localhost");
        assert_eq!(servers[0]["domains"], json!(["domain:avito.ru"]));
        assert_eq!(servers[1]["address"], "1.1.1.1");
        assert_eq!(servers[2]["address"], "8.8.8.8");
        assert_eq!(servers.iter().filter(|v| v.as_str() == Some("1.1.1.1")).count(), 1);
        assert!(servers.iter().any(|v| v.as_str() == Some("localhost")));

        let ping_cfg = built["burstObservatory"]["pingConfig"].as_object().unwrap();
        assert!(!ping_cfg.contains_key("connectivity"));
        assert_eq!(ping_cfg["destination"], "http://www.gstatic.com/generate_204");
        assert_eq!(built["routing"]["balancers"][0]["tag"], "bal_a");
    }
}
