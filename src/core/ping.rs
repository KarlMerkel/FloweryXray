use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::net::TcpStream;
use tokio::process::Command;
use tokio::sync::{mpsc, Semaphore};
use uuid::Uuid;

use crate::core::logger::{AppLogger, LogCategory};
use crate::core::models::{
    AppPaths, AppSettings, CoreKind, PingMode, Protocol, ServerProfile, TunnelMode,
};

#[derive(Debug, Clone)]
pub struct PingUpdate {
    pub server_id: Uuid,
    pub mode: PingMode,
    pub ms: Option<u32>,
    pub error: Option<String>,
}

/// Умный двухэтапный подбор идеального сервера:
/// 1) Быстрый TCP-отсев всех серверов (~0.5 сек) — отбрасывает мёртвые узлы.
/// 2) Реальный HTTP 204 тест (в одном процессе Xray без geo-баз) для топ-24 самых быстрых по TCP.
pub async fn run_smart_best_search(
    servers: Vec<ServerProfile>,
    settings: AppSettings,
    paths: AppPaths,
    skip_tcp_prefilter: bool,
    cancel: Arc<AtomicBool>,
    tx: mpsc::UnboundedSender<PingUpdate>,
    stage_tx: mpsc::UnboundedSender<(String, usize, usize)>,
    logger: AppLogger,
) {
    let t_total = Instant::now();
    let total = servers.len();

    let candidates: Vec<ServerProfile> = if skip_tcp_prefilter {
        logger.info(
            LogCategory::Ping,
            "Пропуск TCP-отсева",
            "TUN активен — TCP-пинг через TUN показывает фиктивные 1–5 мс; сразу проверяем серверы по HTTP 204",
            None,
        );
        servers
    } else {
        logger.info(
            LogCategory::Ping,
            "Умный подбор: старт",
            format!("Этап 1/2: TCP-отсев {total} серверов"),
            None,
        );
        let _ = stage_tx.send(("TCP-отсев".into(), 0, total));

        // Этап 1: быстрый параллельный TCP-отсев (таймаут до 1500 мс)
        let tcp_timeout = Duration::from_millis(settings.ping_timeout_ms.min(1500).max(600));
        let sem = Arc::new(Semaphore::new(24));
        let mut tcp_handles = Vec::with_capacity(total);
        for server in servers.clone() {
            let sem = sem.clone();
            let cancel = cancel.clone();
            let tx = tx.clone();
            let logger = logger.clone();
            tcp_handles.push(tokio::spawn(async move {
                let Ok(_permit) = sem.acquire_owned().await else {
                    return (server, None);
                };
                if cancel.load(Ordering::Relaxed) {
                    return (server, None);
                }
                let (ms, err) = tcp_ping(&server, tcp_timeout).await;
                log_ping_result(&logger, &server.name, PingMode::Tcp, ms, &err);
                let _ = tx.send(PingUpdate {
                    server_id: server.id,
                    mode: PingMode::Tcp,
                    ms,
                    error: err,
                });
                (server, ms)
            }));
        }

        let mut alive: Vec<(ServerProfile, u32)> = Vec::new();
        for h in tcp_handles {
            if let Ok((srv, Some(ms))) = h.await {
                alive.push((srv, ms));
            }
        }

        if cancel.load(Ordering::Relaxed) {
            logger.info(LogCategory::Ping, "Умный подбор отменён", "Остановлено на этапе TCP", None);
            return;
        }

        alive.sort_by_key(|(_, ms)| *ms);
        if alive.is_empty() {
            logger.warn(
                LogCategory::Ping,
                "TCP-отсев пуст",
                "Ни один сервер не ответил по TCP — проверяем все по HTTP 204",
                None,
            );
            servers
        } else {
            alive.into_iter().take(24).map(|(s, _)| s).collect()
        }
    };

    let cand_count = candidates.len();
    logger.info(
        LogCategory::Ping,
        if skip_tcp_prefilter {
            "Умный подбор: HTTP 204"
        } else {
            "Умный подбор: этап 2/2"
        },
        format!("Проверяем HTTP 204 для топ-{cand_count} кандидатов"),
        None,
    );
    let _ = stage_tx.send(("HTTP 204".into(), 0, cand_count));

    let url_timeout = Duration::from_millis(settings.ping_timeout_ms.max(800));
    run_fast_url_ping_batch(
        candidates,
        settings,
        paths,
        url_timeout,
        cancel.clone(),
        tx,
        logger.clone(),
    )
    .await;

    let elapsed = t_total.elapsed().as_millis();
    if cancel.load(Ordering::Relaxed) {
        logger.info(
            LogCategory::Ping,
            "Умный подбор отменён",
            format!("Остановлено пользователем ({elapsed} мс)"),
            None,
        );
    } else {
        logger.info(
            LogCategory::Ping,
            "Умный подбор завершён",
            format!("Идеальный сервер найден за {elapsed} мс"),
            None,
        );
    }
}

pub async fn run_ping_batch(
    servers: Vec<ServerProfile>,
    settings: AppSettings,
    paths: AppPaths,
    mode: PingMode,
    cancel: Arc<AtomicBool>,
    tx: mpsc::UnboundedSender<PingUpdate>,
    logger: AppLogger,
) {
    let t_batch = Instant::now();
    logger.info(
        LogCategory::Ping,
        format!("Старт теста ({})", mode.label()),
        format!(
            "Проверяем {} серверов (таймаут {} мс)",
            servers.len(),
            settings.ping_timeout_ms
        ),
        None,
    );

    let timeout = Duration::from_millis(settings.ping_timeout_ms.max(800));

    match mode {
        PingMode::Tcp => {
            let sem = Arc::new(Semaphore::new(settings.ping_concurrency.max(8).min(32)));
            let mut handles = Vec::with_capacity(servers.len());
            for server in servers {
                let sem = sem.clone();
                let cancel = cancel.clone();
                let tx = tx.clone();
                let logger = logger.clone();
                handles.push(tokio::spawn(async move {
                    let Ok(_permit) = sem.acquire_owned().await else { return };
                    if cancel.load(Ordering::Relaxed) {
                        return;
                    }
                    let (ms, err) = tcp_ping(&server, timeout).await;
                    log_ping_result(&logger, &server.name, mode, ms, &err);
                    let _ = tx.send(PingUpdate {
                        server_id: server.id,
                        mode,
                        ms,
                        error: err,
                    });
                }));
            }
            for h in handles {
                let _ = h.await;
            }
        }
        PingMode::UrlTest => {
            run_fast_url_ping_batch(servers, settings, paths, timeout, cancel.clone(), tx, logger.clone()).await;
        }
    }

    let elapsed_ms = t_batch.elapsed().as_millis();
    if cancel.load(Ordering::Relaxed) {
        logger.info(
            LogCategory::Ping,
            "Пинг отменён",
            format!("Проверка остановлена пользователем ({elapsed_ms} мс)"),
            None,
        );
    } else {
        logger.info(
            LogCategory::Ping,
            "Пинг завершён",
            format!("Все серверы проверены за {elapsed_ms} мс"),
            None,
        );
    }
}

/// Быстрый пакетный HTTP 204 тест:
/// - Все простые Xray-серверы (без balancers/burstObservatory) объединяются в ОДИН процесс xray.exe
///   (без geoip/geosite, без DNS, без sniffing — старт ~150 мс вместо 70×800 мс).
/// - Серверы с balancers или sing-box проверяются лёгкими параллельными инстансами без гео-баз.
async fn run_fast_url_ping_batch(
    servers: Vec<ServerProfile>,
    settings: AppSettings,
    paths: AppPaths,
    timeout: Duration,
    cancel: Arc<AtomicBool>,
    tx: mpsc::UnboundedSender<PingUpdate>,
    logger: AppLogger,
) {
    let mut xray_batched: Vec<(ServerProfile, Value)> = Vec::new();
    let mut individual: Vec<ServerProfile> = Vec::new();

    for srv in servers {
        let core = srv.effective_core(settings.core);
        if core == CoreKind::Xray && paths.xray_exe().exists() {
            if let Some(out) = extract_simple_xray_outbound(&srv, settings.allow_insecure_default) {
                xray_batched.push((srv, out));
                continue;
            }
        }
        individual.push(srv);
    }

    let xray_batched_count = xray_batched.len();
    let individual_count = individual.len();
    logger.debug(
        LogCategory::Ping,
        "План пакетного пинга",
        format!("В одном процессе Xray: {xray_batched_count} | Отдельно: {individual_count}"),
        None,
    );

    let batch_handle = if !xray_batched.is_empty() {
        let settings_b = settings.clone();
        let paths_b = paths.clone();
        let cancel_b = cancel.clone();
        let tx_b = tx.clone();
        let logger_b = logger.clone();
        Some(tokio::spawn(async move {
            run_single_process_xray_batch(
                xray_batched,
                settings_b,
                paths_b,
                timeout,
                cancel_b,
                tx_b,
                logger_b,
            )
            .await;
        }))
    } else {
        None
    };

    // Оставшиеся (sing-box или сложные JSON с balancers/burstObservatory) — не больше 6 одновременно,
    // чтобы не перегружать CPU/сокеты и не вызывать ложных таймаутов!
    if !individual.is_empty() {
        let sem = Arc::new(Semaphore::new(settings.ping_concurrency.min(6).max(1)));
        let mut handles = Vec::with_capacity(individual.len());
        for server in individual {
            let sem = sem.clone();
            let cancel = cancel.clone();
            let tx = tx.clone();
            let logger = logger.clone();
            let settings = settings.clone();
            let paths = paths.clone();
            handles.push(tokio::spawn(async move {
                let Ok(_permit) = sem.acquire_owned().await else { return };
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                let (ms, err) = url_ping_single(&server, &settings, &paths, timeout).await;
                log_ping_result(&logger, &server.name, PingMode::UrlTest, ms, &err);
                let _ = tx.send(PingUpdate {
                    server_id: server.id,
                    mode: PingMode::UrlTest,
                    ms,
                    error: err,
                });
            }));
        }
        for h in handles {
            let _ = h.await;
        }
    }

    if let Some(h) = batch_handle {
        let _ = h.await;
    }
}

/// Проверяет, можно ли безопасно поместить сервер в общий пакетный процесс Xray.
/// Отбрасываем только цепочки с proxySettings.tag (нужен граф outbounds) и не-Xray JSON.
fn extract_simple_xray_outbound(server: &ServerProfile, allow_insecure_default: bool) -> Option<Value> {
    if server.protocol != Protocol::RawJson {
        return crate::core::config_xray::build_xray_outbound(server, allow_insecure_default).ok();
    }
    let raw = server.raw_json.as_ref()?;
    let outbounds = raw.get("outbounds").and_then(|v| v.as_array())?;
    if !outbounds.iter().any(|o| o.get("protocol").is_some()) {
        return None;
    }
    let proxy_out = outbounds.iter().find(|o| {
        let proto = o
            .get("protocol")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_lowercase();
        !matches!(proto.as_str(), "freedom" | "blackhole" | "dns" | "loopback" | "")
    })?;
    let has_chained_proxy = proxy_out
        .get("proxySettings")
        .and_then(|ps| ps.get("tag"))
        .and_then(|t| t.as_str())
        .is_some_and(|t| !t.trim().is_empty());
    if has_chained_proxy {
        return None;
    }
    Some(proxy_out.clone())
}

async fn run_single_process_xray_batch(
    items: Vec<(ServerProfile, Value)>,
    settings: AppSettings,
    paths: AppPaths,
    timeout: Duration,
    cancel: Arc<AtomicBool>,
    tx: mpsc::UnboundedSender<PingUpdate>,
    logger: AppLogger,
) {
    // Выделяем N гарантированно свободных уникальных портов одновременно
    let mut listeners = Vec::with_capacity(items.len());
    let mut assigned_ports = Vec::with_capacity(items.len());
    for _ in 0..items.len() {
        match std::net::TcpListener::bind("127.0.0.1:0") {
            Ok(l) => {
                let port = l.local_addr().map(|a| a.port()).unwrap_or(0);
                assigned_ports.push(port);
                listeners.push(l);
            }
            Err(_) => {
                assigned_ports.push(0);
            }
        }
    }
    drop(listeners);

    let mut inbounds = Vec::with_capacity(items.len());
    let mut outbounds = Vec::with_capacity(items.len() + 1);
    let mut rules = Vec::with_capacity(items.len());
    let mut probes: Vec<(ServerProfile, u16)> = Vec::with_capacity(items.len());

    for (idx, ((srv, mut out), port)) in items.into_iter().zip(assigned_ports).enumerate() {
        if port == 0 {
            let _ = tx.send(PingUpdate {
                server_id: srv.id,
                mode: PingMode::UrlTest,
                ms: None,
                error: Some("Нет свободного порта".into()),
            });
            continue;
        }
        let in_tag = format!("p_{idx}");
        let out_tag = format!("o_{idx}");
        if let Some(obj) = out.as_object_mut() {
            obj.insert("tag".into(), json!(out_tag));
        }
        inbounds.push(json!({
            "tag": in_tag,
            "listen": "127.0.0.1",
            "port": port,
            "protocol": "socks",
            "settings": { "auth": "noauth", "udp": true }
        }));
        outbounds.push(out);
        rules.push(json!({
            "type": "field",
            "inboundTag": [in_tag],
            "outboundTag": out_tag
        }));
        probes.push((srv, port));
    }

    if probes.is_empty() {
        return;
    }
    outbounds.push(json!({ "tag": "direct", "protocol": "freedom" }));

    let cfg = json!({
        "log": { "loglevel": "none", "access": "none" },
        "inbounds": inbounds,
        "outbounds": outbounds,
        "routing": {
            "domainStrategy": "AsIs",
            "rules": rules
        }
    });

    let cfg_path = paths.run_dir.join("ping_batch_xray.json");
    let Ok(text) = serde_json::to_string(&cfg) else {
        return;
    };
    if std::fs::write(&cfg_path, text).is_err() {
        return;
    }

    let mut cmd = Command::new(paths.xray_exe());
    cmd.args(["run", "-c"])
        .arg(&cfg_path)
        .env("XRAY_LOCATION_ASSET", &paths.bin_dir)
        .current_dir(&paths.bin_dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);

    let Ok(mut child) = cmd.spawn() else {
        let _ = std::fs::remove_file(&cfg_path);
        for (srv, _) in probes {
            let _ = tx.send(PingUpdate {
                server_id: srv.id,
                mode: PingMode::UrlTest,
                ms: None,
                error: Some("Не удалось запустить Xray".into()),
            });
        }
        return;
    };

    // Ждём готовности последнего порта в пакете (обычно ~80–200 мс на всё!)
    let check_port = probes.last().map(|(_, p)| *p).unwrap_or(0);
    let wait_start = Instant::now();
    let mut ready = false;
    while wait_start.elapsed() < Duration::from_secs(4) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if let Ok(Some(_)) = child.try_wait() {
            break;
        }
        if TcpStream::connect(("127.0.0.1", check_port)).await.is_ok() {
            ready = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    if !ready {
        let _ = child.kill().await;
        let _ = child.wait().await;
        let _ = std::fs::remove_file(&cfg_path);
        if !cancel.load(Ordering::Relaxed) {
            logger.warn(
                LogCategory::Ping,
                "Пакетный Xray не поднялся",
                "Переключаемся на поштучную проверку серверов",
                None,
            );
            let sem = Arc::new(Semaphore::new(6));
            let mut handles = Vec::with_capacity(probes.len());
            for (srv, _) in probes {
                let sem = sem.clone();
                let settings = settings.clone();
                let paths = paths.clone();
                let cancel = cancel.clone();
                let tx = tx.clone();
                let logger = logger.clone();
                handles.push(tokio::spawn(async move {
                    let Ok(_permit) = sem.acquire_owned().await else { return };
                    if cancel.load(Ordering::Relaxed) {
                        return;
                    }
                    let (ms, err) = url_ping_single(&srv, &settings, &paths, timeout).await;
                    log_ping_result(&logger, &srv.name, PingMode::UrlTest, ms, &err);
                    let _ = tx.send(PingUpdate {
                        server_id: srv.id,
                        mode: PingMode::UrlTest,
                        ms,
                        error: err,
                    });
                }));
            }
            for h in handles {
                let _ = h.await;
            }
        }
        return;
    }

    // Параллельно замеряем HTTP 204 через все порты единого процесса
    let sem = Arc::new(Semaphore::new(settings.ping_concurrency.max(12).min(28)));
    let mut handles = Vec::with_capacity(probes.len());
    for (srv, port) in probes {
        let sem = sem.clone();
        let cancel = cancel.clone();
        let tx = tx.clone();
        let logger = logger.clone();
        let ping_url = settings.ping_url.clone();
        handles.push(tokio::spawn(async move {
            let Ok(_permit) = sem.acquire_owned().await else { return };
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let (ms, err) = probe_socks_http(port, &ping_url, timeout).await;
            log_ping_result(&logger, &srv.name, PingMode::UrlTest, ms, &err);
            let _ = tx.send(PingUpdate {
                server_id: srv.id,
                mode: PingMode::UrlTest,
                ms,
                error: err,
            });
        }));
    }

    for h in handles {
        let _ = h.await;
    }

    let _ = child.kill().await;
    let _ = child.wait().await;
    let _ = std::fs::remove_file(&cfg_path);
}

async fn probe_socks_http(port: u16, url: &str, timeout: Duration) -> (Option<u32>, Option<String>) {
    let proxy = match reqwest::Proxy::all(format!("socks5h://127.0.0.1:{port}")) {
        Ok(p) => p,
        Err(_) => return (None, Some("Ошибка прокси".into())),
    };
    let client = match reqwest::Client::builder()
        .proxy(proxy)
        .timeout(timeout)
        .build()
    {
        Ok(c) => c,
        Err(_) => return (None, Some("Ошибка клиента".into())),
    };

    let t0 = Instant::now();
    match client.get(url).send().await {
        Ok(r) if r.status().is_success() || r.status().as_u16() == 204 => {
            (Some(t0.elapsed().as_millis().max(1) as u32), None)
        }
        Ok(r) => (None, Some(format!("HTTP {}", r.status().as_u16()))),
        Err(e) => (None, Some(short_ping_error(&e))),
    }
}

fn short_ping_error(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        return "Таймаут".into();
    }
    let s = e.to_string().to_lowercase();
    if s.contains("reset") || s.contains("forcibly closed") || s.contains("10054") {
        "Сброс/DPI".into()
    } else if s.contains("refused") || s.contains("10061") {
        "Отклонён".into()
    } else if s.contains("tls") || s.contains("certificate") || s.contains("handshake") {
        "Ошибка TLS".into()
    } else {
        "Нет ответа".into()
    }
}

async fn tcp_ping(server: &ServerProfile, timeout: Duration) -> (Option<u32>, Option<String>) {
    if server.address.is_empty() || server.port == 0 {
        return (None, Some("Пустой адрес".into()));
    }
    let target = format!("{}:{}", server.address, server.port);
    let start = Instant::now();
    match tokio::time::timeout(timeout, TcpStream::connect(&target)).await {
        Ok(Ok(_)) => (Some(start.elapsed().as_millis().max(1) as u32), None),
        Ok(Err(_)) => (None, Some("Недоступен".into())),
        Err(_) => (None, Some("Таймаут".into())),
    }
}

async fn url_ping_single(
    server: &ServerProfile,
    settings: &AppSettings,
    paths: &AppPaths,
    timeout: Duration,
) -> (Option<u32>, Option<String>) {
    let core = server.effective_core(settings.core);
    let exe = match core {
        CoreKind::Xray => paths.xray_exe(),
        CoreKind::SingBox => paths.singbox_exe(),
    };
    if !exe.exists() {
        return (None, Some(format!("{} не скачан", core.label())));
    }

    let Ok(listener) = std::net::TcpListener::bind("127.0.0.1:0") else {
        return (None, Some("Нет порта".into()));
    };
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    drop(listener);
    if port == 0 {
        return (None, Some("Ошибка порта".into()));
    }

    let cfg_res = match core {
        CoreKind::Xray => crate::core::config_xray::build_xray_config(
            server,
            settings,
            paths,
            Some(TunnelMode::SystemProxy),
            Some(port),
            Some(port.wrapping_add(1)),
        ),
        CoreKind::SingBox => crate::core::config_singbox::build_singbox_config(
            server,
            settings,
            Some(TunnelMode::SystemProxy),
            Some(port),
            Some(port.wrapping_add(1)),
        ),
    };
    let Ok(mut cfg) = cfg_res else {
        return (None, Some("Ошибка конфига".into()));
    };
    if let Some(inbs) = cfg.get_mut("inbounds").and_then(|v| v.as_array_mut()) {
        inbs.retain(|i| i.get("tag").and_then(|t| t.as_str()) == Some("socks-in"));
    }
    if core == CoreKind::Xray {
        cfg["log"] = json!({ "loglevel": "none", "access": "none" });
    } else if core == CoreKind::SingBox {
        cfg["log"] = json!({ "level": "fatal" });
    }

    let cfg_path = paths.run_dir.join(format!("ping_{}.json", server.id));
    let Ok(text) = serde_json::to_string(&cfg) else {
        return (None, Some("Ошибка конфига".into()));
    };
    if std::fs::write(&cfg_path, text).is_err() {
        return (None, Some("Ошибка записи".into()));
    }

    let mut cmd = Command::new(&exe);
    match core {
        CoreKind::Xray => {
            cmd.args(["run", "-c"]).arg(&cfg_path);
            cmd.env("XRAY_LOCATION_ASSET", &paths.bin_dir);
        }
        CoreKind::SingBox => {
            cmd.args(["run", "-c"]).arg(&cfg_path);
        }
    }
    cmd.current_dir(&paths.bin_dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);

    let Ok(mut child) = cmd.spawn() else {
        let _ = std::fs::remove_file(&cfg_path);
        return (None, Some("Сбой запуска".into()));
    };

    let wait_start = Instant::now();
    let mut ready = false;
    while wait_start.elapsed() < Duration::from_secs(3) {
        if let Ok(Some(_)) = child.try_wait() {
            break;
        }
        if TcpStream::connect(("127.0.0.1", port)).await.is_ok() {
            ready = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    if !ready {
        let _ = child.kill().await;
        let _ = std::fs::remove_file(&cfg_path);
        return (None, Some("Сбой ядра".into()));
    }

    let res = probe_socks_http(port, &settings.ping_url, timeout).await;
    let _ = child.kill().await;
    let _ = child.wait().await;
    let _ = std::fs::remove_file(&cfg_path);
    res
}

fn log_ping_result(logger: &AppLogger, name: &str, mode: PingMode, ms: Option<u32>, err: &Option<String>) {
    if let Some(ref e) = err {
        logger.trace(
            LogCategory::Ping,
            format!("Пинг «{name}»"),
            format!("Ошибка ({}): {e}", mode.label()),
        );
    } else if let Some(v) = ms {
        logger.trace(
            LogCategory::Ping,
            format!("Пинг «{name}»"),
            format!("{v} мс ({})", mode.label()),
        );
    }
}

/// Быстрая проверка соединения через уже запущенный локальный SOCKS5-порт
pub async fn verify_active_proxy(socks_port: u16, url: &str, timeout: Duration) -> Result<u32, String> {
    let proxy = reqwest::Proxy::all(format!("socks5h://127.0.0.1:{socks_port}"))
        .map_err(|e| format!("Ошибка прокси: {e}"))?;
    let client = reqwest::Client::builder()
        .proxy(proxy)
        .timeout(timeout)
        .build()
        .map_err(|e| format!("Ошибка HTTP-клиента: {e}"))?;
    let t0 = Instant::now();
    let resp = client.get(url).send().await.map_err(|e| e.to_string())?;
    if resp.status().is_success() || resp.status().as_u16() == 204 {
        Ok(t0.elapsed().as_millis().max(1) as u32)
    } else {
        Err(format!("Проверка вернула HTTP {}", resp.status()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_raw_server(raw: Value) -> ServerProfile {
        ServerProfile {
            id: Uuid::new_v4(),
            subscription_id: None,
            name: "Raw".into(),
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
            core_override: None,
            last_tcp_ping_ms: None,
            last_url_ping_ms: None,
            last_ping_error: None,
        }
    }

    #[test]
    fn extract_simple_outbound_accepts_raw_json_with_balancers() {
        let srv = make_raw_server(json!({
            "outbounds": [
                { "tag": "va", "protocol": "vless", "settings": {} },
                { "tag": "direct", "protocol": "freedom" }
            ],
            "burstObservatory": { "subjectSelector": ["va"] },
            "routing": { "balancers": [{ "tag": "bal_a", "selector": ["va"] }] }
        }));
        let out = extract_simple_xray_outbound(&srv, false).unwrap();
        assert_eq!(out["tag"], "va");
        assert_eq!(out["protocol"], "vless");
    }

    #[test]
    fn extract_simple_outbound_rejects_chained_proxy_settings() {
        let srv = make_raw_server(json!({
            "outbounds": [
                {
                    "tag": "va",
                    "protocol": "vless",
                    "proxySettings": { "tag": "relay" }
                },
                { "tag": "relay", "protocol": "vless" }
            ]
        }));
        assert!(extract_simple_xray_outbound(&srv, false).is_none());
    }
}
