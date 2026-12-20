use serde_json::{json, Value};

use crate::core::models::{
    AppSettings, Protocol, RoutingPreset, RuleAction, ServerProfile, TunnelMode,
};

pub fn build_singbox_config(
    server: &ServerProfile,
    settings: &AppSettings,
    mode_override: Option<TunnelMode>,
    socks_port_override: Option<u16>,
    http_port_override: Option<u16>,
) -> Result<Value, String> {
    let mode = mode_override.unwrap_or(settings.tunnel_mode);
    let socks_port = socks_port_override.unwrap_or(settings.socks_port);
    let http_port = http_port_override.unwrap_or(settings.http_port);

    let mut inbounds = vec![
        json!({
            "type": "socks",
            "tag": "socks-in",
            "listen": "127.0.0.1",
            "listen_port": socks_port
        }),
        json!({
            "type": "http",
            "tag": "http-in",
            "listen": "127.0.0.1",
            "listen_port": http_port
        }),
    ];

    if mode == TunnelMode::TunNative {
        inbounds.push(json!({
            "type": "tun",
            "tag": "tun-in",
            "interface_name": settings.tun_interface_name,
            "address": ["172.19.0.1/30"],
            "mtu": settings.mtu,
            "auto_route": true,
            "strict_route": true,
            "stack": "mixed"
        }));
    }

    let proxy_outbound = build_singbox_outbound(server, settings.allow_insecure_default)?;

    let mut route_rules = vec![
        json!({ "action": "sniff" }),
        json!({ "protocol": "dns", "action": "hijack-dns" }),
        json!({ "ip_is_private": true, "outbound": "direct" }),
    ];

    // Нативное исключение процессов — работает в sing-box TUN!
    let excluded: Vec<String> = settings
        .excluded_processes
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if !excluded.is_empty() {
        let mut names = Vec::new();
        let mut paths = Vec::new();
        for item in excluded {
            if item.contains('\\') || item.contains('/') {
                paths.push(item);
            } else {
                names.push(item);
            }
        }
        if !names.is_empty() {
            route_rules.push(json!({ "process_name": names, "outbound": "direct" }));
        }
        if !paths.is_empty() {
            route_rules.push(json!({ "process_path": paths, "outbound": "direct" }));
        }
    }

    // Кастомные правила пользователя
    for r in settings.custom_rules.iter().filter(|r| r.enabled && !r.pattern.trim().is_empty()) {
        let out = match r.action {
            RuleAction::Direct => "direct",
            RuleAction::Proxy => "proxy",
            RuleAction::Block => "block",
        };
        let p = r.pattern.trim();
        if p.starts_with("ip:") || p.parse::<std::net::IpAddr>().is_ok() || p.contains('/') {
            let ip = p.strip_prefix("ip:").unwrap_or(p);
            if out == "block" {
                route_rules.push(json!({ "ip_cidr": [ip], "action": "reject" }));
            } else {
                route_rules.push(json!({ "ip_cidr": [ip], "outbound": out }));
            }
        } else if let Some(full) = p.strip_prefix("full:") {
            if out == "block" {
                route_rules.push(json!({ "domain": [full], "action": "reject" }));
            } else {
                route_rules.push(json!({ "domain": [full], "outbound": out }));
            }
        } else if let Some(kw) = p.strip_prefix("keyword:") {
            if out == "block" {
                route_rules.push(json!({ "domain_keyword": [kw], "action": "reject" }));
            } else {
                route_rules.push(json!({ "domain_keyword": [kw], "outbound": out }));
            }
        } else {
            let dom = p.strip_prefix("domain:").unwrap_or(p);
            if out == "block" {
                route_rules.push(json!({ "domain_suffix": [dom], "action": "reject" }));
            } else {
                route_rules.push(json!({ "domain_suffix": [dom], "outbound": out }));
            }
        }
    }

    let final_out = match settings.routing_preset {
        RoutingPreset::AllVpn => "proxy",
        RoutingPreset::BypassRuLan => {
            route_rules.push(json!({
                "domain_suffix": [".ru", ".su", ".xn--p1ai", "yandex.net", "vk.com", "gosuslugi.ru", "sberbank.ru", "tbank.ru"],
                "outbound": "direct"
            }));
            "proxy"
        }
        RoutingPreset::ProxyListOnly => "direct",
    };

    let dns_remote_server = parse_dns_server(&settings.dns_remote, "dns-remote", Some("proxy"));
    let dns_direct_server = parse_dns_server(&settings.dns_direct, "dns-direct", None);

    let mut dns_rules = Vec::new();
    if settings.routing_preset == RoutingPreset::BypassRuLan {
        dns_rules.push(json!({
            "domain_suffix": [".ru", ".su", ".xn--p1ai"],
            "server": "dns-direct"
        }));
    }

    Ok(json!({
        "log": { "level": "warn", "timestamp": true },
        "dns": {
            "servers": [dns_remote_server, dns_direct_server],
            "rules": dns_rules,
            "final": "dns-remote",
            "strategy": "ipv4_only"
        },
        "inbounds": inbounds,
        "outbounds": [
            proxy_outbound,
            { "type": "direct", "tag": "direct" }
        ],
        "route": {
            "auto_detect_interface": true,
            "default_domain_resolver": "dns-direct",
            "rules": route_rules,
            "final": final_out
        }
    }))
}

fn parse_dns_server(addr: &str, tag: &str, detour: Option<&str>) -> Value {
    let trimmed = addr.trim();
    let mut obj = if trimmed.starts_with("https://") {
        let no_scheme = trimmed.trim_start_matches("https://");
        let (server, path) = match no_scheme.split_once('/') {
            Some((h, p)) => (h, format!("/{p}")),
            None => (no_scheme, "/dns-query".into()),
        };
        json!({
            "type": "https",
            "tag": tag,
            "server": server,
            "path": path
        })
    } else {
        json!({
            "type": "udp",
            "tag": tag,
            "server": trimmed
        })
    };
    if let (Some(d), Some(m)) = (detour, obj.as_object_mut()) {
        m.insert("detour".into(), json!(d));
    }
    obj
}

pub fn build_singbox_outbound(server: &ServerProfile, allow_insecure_default: bool) -> Result<Value, String> {
    let allow_insecure = server.insecure || allow_insecure_default;

    if server.protocol == Protocol::RawJson {
        return convert_raw_json_to_singbox(server, allow_insecure);
    }

    let tls = build_singbox_tls(server, allow_insecure);
    let transport = build_singbox_transport(server);

    match server.protocol {
        Protocol::Vless => {
            let mut out = json!({
                "type": "vless",
                "tag": "proxy",
                "server": server.address,
                "server_port": server.port,
                "uuid": server.uuid_or_pass.clone().unwrap_or_default()
            });
            if let Some(flow) = &server.flow {
                out["flow"] = json!(flow);
            }
            if let Some(t) = tls {
                out["tls"] = t;
            }
            if let Some(tr) = transport {
                out["transport"] = tr;
            }
            Ok(out)
        }
        Protocol::Vmess => {
            let mut out = json!({
                "type": "vmess",
                "tag": "proxy",
                "server": server.address,
                "server_port": server.port,
                "uuid": server.uuid_or_pass.clone().unwrap_or_default(),
                "security": server.cipher.clone().unwrap_or_else(|| "auto".into()),
                "alter_id": server.alter_id
            });
            if let Some(t) = tls {
                out["tls"] = t;
            }
            if let Some(tr) = transport {
                out["transport"] = tr;
            }
            Ok(out)
        }
        Protocol::Trojan => {
            let mut out = json!({
                "type": "trojan",
                "tag": "proxy",
                "server": server.address,
                "server_port": server.port,
                "password": server.uuid_or_pass.clone().unwrap_or_default()
            });
            if let Some(t) = tls {
                out["tls"] = t;
            }
            if let Some(tr) = transport {
                out["transport"] = tr;
            }
            Ok(out)
        }
        Protocol::Shadowsocks => Ok(json!({
            "type": "shadowsocks",
            "tag": "proxy",
            "server": server.address,
            "server_port": server.port,
            "method": server.cipher.clone().unwrap_or_else(|| "aes-256-gcm".into()),
            "password": server.uuid_or_pass.clone().unwrap_or_default()
        })),
        Protocol::Hysteria2 => {
            let mut out = json!({
                "type": "hysteria2",
                "tag": "proxy",
                "server": server.address,
                "server_port": server.port,
                "password": server.uuid_or_pass.clone().unwrap_or_default(),
                "tls": {
                    "enabled": true,
                    "server_name": server.sni.clone().unwrap_or_else(|| server.address.clone()),
                    "insecure": allow_insecure
                }
            });
            if let Some(obfs_type) = &server.obfs {
                out["obfs"] = json!({
                    "type": obfs_type,
                    "password": server.obfs_password.clone().unwrap_or_default()
                });
            }
            Ok(out)
        }
        Protocol::RawJson => unreachable!(),
    }
}

fn build_singbox_tls(server: &ServerProfile, allow_insecure: bool) -> Option<Value> {
    match server.security.as_str() {
        "reality" => Some(json!({
            "enabled": true,
            "server_name": server.sni.clone().unwrap_or_else(|| server.address.clone()),
            "utls": {
                "enabled": true,
                "fingerprint": server.fingerprint.clone().unwrap_or_else(|| "chrome".into())
            },
            "reality": {
                "enabled": true,
                "public_key": server.public_key.clone().unwrap_or_default(),
                "short_id": server.short_id.clone().unwrap_or_default()
            }
        })),
        "tls" => {
            let mut tls = json!({
                "enabled": true,
                "server_name": server.sni.clone().or_else(|| server.host.clone()).unwrap_or_else(|| server.address.clone()),
                "insecure": allow_insecure,
                "utls": {
                    "enabled": true,
                    "fingerprint": server.fingerprint.clone().unwrap_or_else(|| "chrome".into())
                }
            });
            if !server.alpn.is_empty() {
                tls["alpn"] = json!(server.alpn);
            }
            Some(tls)
        }
        _ => None,
    }
}

fn build_singbox_transport(server: &ServerProfile) -> Option<Value> {
    match server.transport.as_str() {
        "ws" => {
            let mut headers = serde_json::Map::new();
            if let Some(h) = &server.host {
                headers.insert("Host".into(), json!(h));
            }
            Some(json!({
                "type": "ws",
                "path": server.path.clone().unwrap_or_else(|| "/".into()),
                "headers": headers
            }))
        }
        "grpc" => Some(json!({
            "type": "grpc",
            "service_name": server.service_name.clone().or_else(|| server.path.clone()).unwrap_or_default()
        })),
        "httpupgrade" => Some(json!({
            "type": "httpupgrade",
            "path": server.path.clone().unwrap_or_else(|| "/".into()),
            "host": server.host.clone().unwrap_or_else(|| server.address.clone())
        })),
        _ => None,
    }
}

/// Поддерживает и нативный sing-box JSON, и базовую конвертацию Xray JSON outbound -> sing-box outbound.
fn convert_raw_json_to_singbox(server: &ServerProfile, allow_insecure: bool) -> Result<Value, String> {
    let raw = server
        .raw_json
        .as_ref()
        .ok_or("У JSON-сервера отсутствует содержимое")?;
    let outbounds = raw
        .get("outbounds")
        .and_then(|v| v.as_array())
        .ok_or("В JSON-конфиге отсутствует секция outbounds")?;

    // Если это уже sing-box формат (поле type)
    if let Some(sb_out) = outbounds.iter().find(|o| {
        if let Some(t) = o.get("type").and_then(|v| v.as_str()) {
            !matches!(t, "direct" | "block" | "dns" | "selector" | "urltest")
        } else {
            false
        }
    }) {
        let mut cloned = sb_out.clone();
        if let Some(obj) = cloned.as_object_mut() {
            obj.insert("tag".into(), json!("proxy"));
        }
        return Ok(cloned);
    }

    // Иначе пробуем аккуратно сконвертировать популярные Xray JSON outbound'ы (vless / hysteria)
    let x_out = outbounds
        .iter()
        .find(|o| {
            let p = o.get("protocol").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
            !matches!(p.as_str(), "freedom" | "blackhole" | "dns" | "")
        })
        .ok_or("Не найден прокси-outbound в JSON-конфиге")?;

    let proto = x_out.get("protocol").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
    match proto.as_str() {
        "vless" => {
            let vnext = x_out
                .get("settings")
                .and_then(|s| s.get("vnext"))
                .and_then(|a| a.as_array())
                .and_then(|a| a.first())
                .ok_or("VLESS JSON: отсутствует vnext")?;
            let user = vnext
                .get("users")
                .and_then(|a| a.as_array())
                .and_then(|a| a.first())
                .ok_or("VLESS JSON: отсутствует user")?;
            let stream = x_out.get("streamSettings").cloned().unwrap_or(json!({}));
            let security = stream.get("security").and_then(|v| v.as_str()).unwrap_or("none");
            let network = stream.get("network").and_then(|v| v.as_str()).unwrap_or("tcp");

            let temp = ServerProfile {
                protocol: Protocol::Vless,
                address: vnext.get("address").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                port: vnext.get("port").and_then(|v| v.as_u64()).unwrap_or(443) as u16,
                uuid_or_pass: user.get("id").and_then(|v| v.as_str()).map(String::from),
                flow: user.get("flow").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(String::from),
                security: security.to_lowercase(),
                transport: network.to_lowercase(),
                sni: stream.get("realitySettings").or_else(|| stream.get("tlsSettings")).and_then(|t| t.get("serverName")).and_then(|v| v.as_str()).map(String::from),
                fingerprint: stream.get("realitySettings").or_else(|| stream.get("tlsSettings")).and_then(|t| t.get("fingerprint")).and_then(|v| v.as_str()).map(String::from),
                public_key: stream.get("realitySettings").and_then(|t| t.get("publicKey")).and_then(|v| v.as_str()).map(String::from),
                short_id: stream.get("realitySettings").and_then(|t| t.get("shortId")).and_then(|v| v.as_str()).map(String::from),
                path: stream.get("wsSettings").or_else(|| stream.get("httpupgradeSettings")).and_then(|t| t.get("path")).and_then(|v| v.as_str()).map(String::from),
                service_name: stream.get("grpcSettings").and_then(|t| t.get("serviceName")).and_then(|v| v.as_str()).map(String::from),
                insecure: allow_insecure,
                ..server.clone()
            };
            build_singbox_outbound(&temp, allow_insecure)
        }
        "hysteria" | "hysteria2" => {
            let s = x_out.get("settings").cloned().unwrap_or(json!({}));
            let stream = x_out.get("streamSettings").cloned().unwrap_or(json!({}));
            let addr = s.get("address").and_then(|v| v.as_str()).unwrap_or(&server.address);
            let port = s.get("port").and_then(|v| v.as_u64()).unwrap_or(server.port as u64) as u16;
            let auth = stream
                .get("hysteriaSettings")
                .and_then(|h| h.get("auth"))
                .or_else(|| s.get("auth"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let sni = stream
                .get("tlsSettings")
                .and_then(|t| t.get("serverName"))
                .and_then(|v| v.as_str())
                .unwrap_or(addr);
            let has_pinned_cert = stream
                .get("tlsSettings")
                .and_then(|t| t.get("pinnedPeerCertSha256"))
                .and_then(|v| v.as_str())
                .is_some_and(|s| !s.is_empty());
            let insecure = stream
                .get("tlsSettings")
                .and_then(|t| t.get("allowInsecure"))
                .and_then(|v| v.as_bool())
                .unwrap_or(allow_insecure || has_pinned_cert);
            Ok(json!({
                "type": "hysteria2",
                "tag": "proxy",
                "server": addr,
                "server_port": port,
                "password": auth,
                "tls": {
                    "enabled": true,
                    "server_name": sni,
                    "insecure": insecure
                }
            }))
        }
        other => Err(format!(
            "Xray JSON с протоколом '{other}' не конвертируется автоматически — переключи ядро для этого сервера на Xray"
        )),
    }
}
