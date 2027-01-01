use std::fs;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::TcpStream;
use tokio::process::{Child, Command};

use crate::core::logger::{AppLogger, LogCategory};
use crate::core::models::{
    AppPaths, AppSettings, ConnectionPhase, CoreKind, ServerProfile, TunnelMode,
};

/// Windows Job Object: при закрытии или даже жёстком завершении FloweryXray
/// ОС гарантированно убивает все дочерние процессы (xray, sing-box, tun2proxy).
#[cfg(windows)]
pub struct KillJob {
    handle: windows::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
unsafe impl Send for KillJob {}
#[cfg(windows)]
unsafe impl Sync for KillJob {}

#[cfg(windows)]
impl KillJob {
    pub fn new() -> Option<Self> {
        use windows::Win32::System::JobObjects::{
            CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        unsafe {
            let h = CreateJobObjectW(None, None).ok()?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let _ = SetInformationJobObject(
                h,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            Some(Self { handle: h })
        }
    }

    pub fn attach(&self, pid: u32) -> bool {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::JobObjects::AssignProcessToJobObject;
        use windows::Win32::System::Threading::{OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE};
        unsafe {
            let Ok(proc_h) = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, false, pid) else {
                return false;
            };
            let ok = AssignProcessToJobObject(self.handle, proc_h).is_ok();
            let _ = CloseHandle(proc_h);
            ok
        }
    }
}

#[cfg(windows)]
impl Drop for KillJob {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

#[cfg(not(windows))]
pub struct KillJob;

#[cfg(not(windows))]
impl KillJob {
    pub fn new() -> Option<Self> {
        Some(Self)
    }
    pub fn attach(&self, _pid: u32) -> bool {
        true
    }
}

pub struct RunningTunnel {
    pub core_child: Child,
    pub tun2_child: Option<Child>,
    pub core_kind: CoreKind,
    pub mode: TunnelMode,
    pub socks_port: u16,
    pub http_port: u16,
    pub tun_interface_name: String,
    _job: Option<Arc<KillJob>>,
}

impl RunningTunnel {
    pub async fn stop(&mut self, logger: &AppLogger) {
        if let Some(mut t) = self.tun2_child.take() {
            logger.debug(LogCategory::Tun, "Остановка tun2proxy", "Отправляем сигнал завершения", None);
            let _ = t.kill().await;
            let _ = t.wait().await;
        }
        logger.debug(
            LogCategory::Core,
            format!("Остановка {}", self.core_kind.label()),
            "Завершаем процесс ядра",
            None,
        );
        let _ = self.core_child.kill().await;
        let _ = self.core_child.wait().await;
        if self.mode.is_tun() {
            wait_tun_adapter_gone(&self.tun_interface_name, Duration::from_millis(1200)).await;
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        logger.info(
            LogCategory::Core,
            "Туннель остановлен",
            format!("Процесс {} чисто завершён", self.core_kind.label()),
            None,
        );
    }

    pub fn try_check_alive(&mut self) -> Option<String> {
        if let Ok(Some(status)) = self.core_child.try_wait() {
            return Some(format!(
                "Процесс {} неожиданно завершился (код: {status})",
                self.core_kind.label()
            ));
        }
        if let Some(t) = self.tun2_child.as_mut() {
            if let Ok(Some(status)) = t.try_wait() {
                return Some(format!(
                    "Процесс tun2proxy неожиданно завершился (код: {status})"
                ));
            }
        }
        None
    }
}

pub async fn start_tunnel<F>(
    server: &ServerProfile,
    settings: &AppSettings,
    paths: &AppPaths,
    logger: &AppLogger,
    on_phase: F,
) -> Result<RunningTunnel, String>
where
    F: Fn(ConnectionPhase) + Send + Sync,
{
    let core_kind = server.effective_core(settings.core);
    let mode = settings.tunnel_mode;
    let display_name = server.display_title();
    let core_exe = match core_kind {
        CoreKind::Xray => paths.xray_exe(),
        CoreKind::SingBox => paths.singbox_exe(),
    };

    if !core_exe.exists() {
        return Err(format!(
            "program not found: {} (скачай ядро в «Настройки → Ядра»)",
            core_exe.display()
        ));
    }
    if mode == TunnelMode::Tun2Proxy {
        let missing = if cfg!(windows) {
            !paths.tun2proxy_exe().exists() || !paths.wintun_dll().exists()
        } else {
            !paths.tun2proxy_exe().exists()
        };
        if missing {
            return Err("wintun.dll / tun2proxy-bin not found (скачай в «Настройки → Ядра»)".into());
        }
    }

    // 1. Генерация конфига
    on_phase(ConnectionPhase::GeneratingConfig);
    let config_json = match core_kind {
        CoreKind::Xray => {
            crate::core::config_xray::build_xray_config(server, settings, paths, None, None, None)?
        }
        CoreKind::SingBox => {
            crate::core::config_singbox::build_singbox_config(server, settings, None, None, None)?
        }
    };

    let cfg_path = paths.run_dir.join(match core_kind {
        CoreKind::Xray => "xray_active.json",
        CoreKind::SingBox => "singbox_active.json",
    });
    let pretty = serde_json::to_string_pretty(&config_json)
        .map_err(|e| format!("Ошибка сериализации конфига: {e}"))?;
    fs::write(&cfg_path, &pretty).map_err(|e| format!("Ошибка записи конфига: {e}"))?;

    logger.debug(
        LogCategory::Config,
        "Конфиг создан",
        format!(
            "Ядро: {} | Режим: {} | Сервер: {}",
            core_kind.label(),
            mode.label(),
            display_name
        ),
        Some(cfg_path.display().to_string()),
    );

    // 2. Если предыдущий TUN-адаптер ещё не освободился — дожидаемся его исчезновения
    if mode.is_tun() && crate::platform::netstats::is_tun_adapter_up(&settings.tun_interface_name) {
        logger.debug(
            LogCategory::Tun,
            "Ожидание освобождения TUN",
            format!("Адаптер {} ещё активен — ждём завершения", settings.tun_interface_name),
            None,
        );
        wait_tun_adapter_gone(&settings.tun_interface_name, Duration::from_millis(1200)).await;
    }

    // 3. Сразу запускаем ядро в Job Object (без повторного xray -test, который дважды грузил geoip/geosite!)
    on_phase(ConnectionPhase::StartingCore);
    let max_attempts = if mode == TunnelMode::TunNative { 2 } else { 1 };
    let mut last_err: Option<String> = None;
    let mut spawned_core: Option<(Child, Option<Arc<KillJob>>)> = None;

    for attempt in 0..max_attempts {
        let job = KillJob::new().map(Arc::new);
        let mut cmd = Command::new(&core_exe);
        match core_kind {
            CoreKind::Xray => {
                cmd.args(["run", "-c"]).arg(&cfg_path);
                cmd.env("XRAY_LOCATION_ASSET", &paths.bin_dir);
            }
            CoreKind::SingBox => {
                cmd.args(["run", "-c"]).arg(&cfg_path);
            }
        }
        cmd.current_dir(&paths.bin_dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW

        logger.info(
            LogCategory::Core,
            format!("Запуск {}", core_kind.label()),
            format!("Подключение к «{}» ({})", display_name, mode.label()),
            Some(format!("SOCKS: {} | HTTP: {}", settings.socks_port, settings.http_port)),
        );

        let mut core_child = cmd
            .spawn()
            .map_err(|e| format!("Не удалось запустить {}: {e}", core_exe.display()))?;

        if let (Some(j), Some(pid)) = (&job, core_child.id()) {
            let attached = j.attach(pid);
            logger.trace(
                LogCategory::Windows,
                "Job Object",
                format!("{} PID={pid} привязан к Job Object: {attached}", core_kind.label()),
            );
        }

        spawn_pipe_logger(core_child.stdout.take(), core_kind.label(), "stdout", logger.clone());
        spawn_pipe_logger(core_child.stderr.take(), core_kind.label(), "stderr", logger.clone());

        // 4. Ждём готовности локального SOCKS-порта (до 12 секунд с шагом 25мс)
        match wait_local_port(settings.socks_port, &mut core_child, Duration::from_secs(12)).await {
            Ok(()) => {
                spawned_core = Some((core_child, job));
                break;
            }
            Err(e) => {
                let _ = core_child.kill().await;
                let _ = core_child.wait().await;
                let is_early_exit = e.contains("Ядро завершилось до открытия порта");
                if attempt + 1 < max_attempts && is_early_exit {
                    logger.debug(
                        LogCategory::Tun,
                        "Повторный запуск TUN",
                        "Ядро завершилось на старте (возможна гонка Wintun) — ждём и пробуем ещё раз",
                        Some(e),
                    );
                    wait_tun_adapter_gone(&settings.tun_interface_name, Duration::from_millis(800))
                        .await;
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    continue;
                }
                last_err = Some(e);
                break;
            }
        }
    }

    let Some((mut core_child, job)) = spawned_core else {
        return Err(last_err.unwrap_or_else(|| "Не удалось запустить ядро".into()));
    };
    logger.debug(
        LogCategory::Core,
        "Локальный порт готов",
        format!("127.0.0.1:{} принимает соединения", settings.socks_port),
        None,
    );

    // 5. Если режим TUN — явно показываем шаг поднятия адаптера
    if mode == TunnelMode::TunNative {
        on_phase(ConnectionPhase::StartingTun);
        let check_start = tokio::time::Instant::now();
        while check_start.elapsed() < Duration::from_millis(180) {
            if let Ok(Some(st)) = core_child.try_wait() {
                let _ = core_child.wait().await;
                return Err(format!("Ядро завершилось до открытия порта {} (код: {st})", settings.socks_port));
            }
            if crate::platform::netstats::read_tun_counters(&settings.tun_interface_name).is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    // 6. Если режим tun2proxy — поднимаем его поверх SOCKS5
    let tun2_child = if mode == TunnelMode::Tun2Proxy {
        on_phase(ConnectionPhase::StartingTun);
        // Резолвим домен сервера в IPv4/IPv6 для корректного --bypass
        let mut bypass_ips: Vec<String> = Vec::new();
        if let Ok(ip) = server.address.parse::<std::net::IpAddr>() {
            bypass_ips.push(match ip {
                std::net::IpAddr::V4(v4) => format!("{v4}/32"),
                std::net::IpAddr::V6(v6) => format!("{v6}/128"),
            });
        } else if !server.address.is_empty() {
            if let Ok(addrs) = tokio::net::lookup_host((server.address.as_str(), server.port)).await {
                for sa in addrs.take(4) {
                    let cidr = match sa.ip() {
                        std::net::IpAddr::V4(v4) => format!("{v4}/32"),
                        std::net::IpAddr::V6(v6) => format!("{v6}/128"),
                    };
                    if !bypass_ips.contains(&cidr) {
                        bypass_ips.push(cidr);
                    }
                }
            }
        }
        // Для raw JSON с несколькими outbound'ами (br/br-2/br-3) тоже добавляем их IP в --bypass
        if let Some(raw) = &server.raw_json {
            if let Some(obs) = raw.get("outbounds").and_then(|v| v.as_array()) {
                for o in obs {
                    let addr = o
                        .get("settings")
                        .and_then(|s| s.get("vnext"))
                        .and_then(|a| a.as_array())
                        .and_then(|a| a.first())
                        .and_then(|v| v.get("address"))
                        .and_then(|v| v.as_str())
                        .or_else(|| {
                            o.get("settings")
                                .and_then(|s| s.get("address"))
                                .and_then(|v| v.as_str())
                        });
                    if let Some(a) = addr {
                        if let Ok(ip) = a.parse::<std::net::IpAddr>() {
                            let cidr = match ip {
                                std::net::IpAddr::V4(v4) => format!("{v4}/32"),
                                std::net::IpAddr::V6(v6) => format!("{v6}/128"),
                            };
                            if !bypass_ips.contains(&cidr) {
                                bypass_ips.push(cidr);
                            }
                        }
                    }
                }
            }
        }

        let mut tcmd = Command::new(paths.tun2proxy_exe());
        tcmd.args([
            "--proxy",
            &format!("socks5://127.0.0.1:{}", settings.socks_port),
            "--tun",
            &settings.tun_interface_name,
            "--dns",
            "virtual",
            "--setup",
            "--mtu",
            &settings.mtu.to_string(),
            "--max-sessions",
            "2048",
            "--tcp-timeout",
            "120",
            "--udp-timeout",
            "15",
            "--exit-on-fatal-error",
            "--verbosity",
            "warn",
        ]);
        for cidr in &bypass_ips {
            tcmd.args(["--bypass", cidr]);
        }
        tcmd.current_dir(&paths.bin_dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(windows)]
        tcmd.creation_flags(0x0800_0000);

        logger.info(
            LogCategory::Tun,
            "Запуск tun2proxy",
            format!(
                "Поднимаем {} через SOCKS5:{} (bypass: {}, max-sessions: 2048)",
                settings.tun_interface_name,
                settings.socks_port,
                bypass_ips.len()
            ),
            Some(bypass_ips.join(", ")),
        );

        let mut tc = tcmd
            .spawn()
            .map_err(|e| format!("Не удалось запустить tun2proxy-bin.exe: {e}"))?;
        if let (Some(j), Some(pid)) = (&job, tc.id()) {
            j.attach(pid);
        }
        spawn_pipe_logger(tc.stdout.take(), "tun2proxy", "stdout", logger.clone());
        spawn_pipe_logger(tc.stderr.take(), "tun2proxy", "stderr", logger.clone());

        tokio::time::sleep(Duration::from_millis(250)).await;
        if let Ok(Some(st)) = tc.try_wait() {
            let _ = core_child.kill().await;
            let _ = core_child.wait().await;
            return Err(format!("tun2proxy завершился сразу после запуска (код: {st})"));
        }
        Some(tc)
    } else {
        None
    };

    Ok(RunningTunnel {
        core_child,
        tun2_child,
        core_kind,
        mode,
        socks_port: settings.socks_port,
        http_port: settings.http_port,
        tun_interface_name: settings.tun_interface_name.clone(),
        _job: job,
    })
}

async fn wait_tun_adapter_gone(interface_name: &str, max_wait: Duration) {
    let start = tokio::time::Instant::now();
    while start.elapsed() < max_wait {
        if !crate::platform::netstats::is_tun_adapter_up(interface_name) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn wait_local_port(port: u16, child: &mut Child, timeout: Duration) -> Result<(), String> {
    let start = tokio::time::Instant::now();
    while start.elapsed() < timeout {
        if let Ok(Some(st)) = child.try_wait() {
            return Err(format!("Ядро завершилось до открытия порта {port} (код: {st})"));
        }
        if TcpStream::connect(("127.0.0.1", port)).await.is_ok() {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    Err(format!("Таймаут ожидания локального порта 127.0.0.1:{port}"))
}

fn spawn_pipe_logger<R>(stream: Option<R>, core_name: &str, kind: &'static str, logger: AppLogger)
where
    R: tokio::io::AsyncRead + Unpin + Send + 'static,
{
    let Some(r) = stream else { return };
    let name = core_name.to_string();
    tokio::spawn(async move {
        let mut lines = BufReader::new(r).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            logger.core_line(&name, kind, &line);
        }
    });
}

/// Убивает зависшие процессы сторонних или прошлых запусков ядер (xray, sing-box, tun2proxy-bin)
pub fn kill_stale_core_processes(logger: &AppLogger) -> usize {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let targets = ["xray.exe", "sing-box.exe", "tun2proxy-bin.exe"];
        let mut killed = 0usize;
        for name in targets {
            let out = std::process::Command::new("taskkill")
                .args(["/F", "/IM", name])
                .creation_flags(0x0800_0000)
                .output();
            if let Ok(o) = out {
                if o.status.success() {
                    killed += 1;
                    logger.warn(
                        LogCategory::Windows,
                        "Зачистка процессов",
                        format!("Остановлен зависший процесс {name}"),
                        None,
                    );
                }
            }
        }
        if killed == 0 {
            logger.info(
                LogCategory::Windows,
                "Зачистка процессов",
                "Зависших процессов xray / sing-box / tun2proxy не найдено",
                None,
            );
        }
        killed
    }
    #[cfg(not(windows))]
    {
        let targets = ["xray", "sing-box", "tun2proxy-bin"];
        let mut killed = 0usize;
        for name in targets {
            let out = std::process::Command::new("pkill")
                .args(["-9", "-x", name])
                .output();
            if let Ok(o) = out {
                if o.status.success() {
                    killed += 1;
                    logger.warn(
                        LogCategory::Windows,
                        "Зачистка процессов",
                        format!("Остановлен зависший процесс {name}"),
                        None,
                    );
                }
            }
        }
        killed
    }
}
