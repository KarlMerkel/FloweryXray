use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use eframe::egui;
use raw_window_handle::HasWindowHandle;
use tokio::sync::{mpsc, Mutex};
use uuid::Uuid;

use crate::core::ipcheck::{fetch_ip_geo, IpGeoInfo};
use crate::core::logger::{AppLogger, LogCategory, LogLevel};
use crate::core::models::{
    AppPaths, AppStateData, ComponentKind, ConnectionPhase, PingMode, RuleAction, ServerProfile,
    Subscription, ThemeMode, TunnelMode,
};
use crate::core::ping::{run_ping_batch, run_smart_best_search, verify_active_proxy, PingUpdate};
use crate::core::process::{kill_stale_core_processes, start_tunnel, RunningTunnel};
use crate::core::subscription::{fetch_subscription, SubscriptionFetchResult, UA_PRESETS};
use crate::core::updater::{detect_installed_versions, download_component, UpdateProgress};
use crate::core::uri_parser::parse_uri;
use crate::mascot::MascotTextures;
use crate::platform::dwm::{apply_window_glass, extract_hwnd, hide_window, show_and_focus_window};
use crate::platform::hotkey::HotkeyController;
use crate::platform::hwid::DeviceIdentity;
use crate::platform::is_elevated;
use crate::platform::netstats::{read_tun_counters, TunByteCounters};
use crate::platform::power::{PowerEvent, PowerMonitor};
use crate::platform::sysproxy::{enable_system_proxy, restore_system_proxy};
use crate::platform::tray::{AppTray, TrayCallbacks, TrayCommand, TrayStatus};
use crate::storage::{load_state, save_state};
use crate::theme::{apply_theme, setup_fonts, Palette};
use crate::ui::Page;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerFilter {
    All,
    Favorites,
    Working,
    Vless,
    Hysteria,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifyState {
    Idle,
    Checking,
    Ok(u32),
    Failed(String),
}

pub enum AppEvent {
    Phase(ConnectionPhase),
    Connected { gen: u64 },
    VerifyResult { gen: u64, result: Result<u32, String> },
    LiveHealthResult(Option<u32>),
    ResumeReconnect { gen: u64 },
    DirectIp { gen: u64, result: Result<IpGeoInfo, String> },
    VpnIp { gen: u64, result: Result<IpGeoInfo, String> },
    Disconnected,
    ConnectFailed(String),
    SubResult { id: Uuid, result: Result<SubscriptionFetchResult, String> },
    Ping(PingUpdate),
    PingStage { label: String, total: usize },
    PingFinished,
    Update(UpdateProgress),
    Toast(String),
}

pub struct FloweryApp {
    pub rt: tokio::runtime::Handle,
    pub paths: AppPaths,
    pub logger: AppLogger,
    pub device: DeviceIdentity,
    pub data: AppStateData,
    pub is_admin: bool,

    pub page: Page,
    pub phase: ConnectionPhase,
    pub verify_state: VerifyState,
    pub verify_gen: u64,
    pub connect_gen: Arc<AtomicU64>,
    pub connect_started: Option<Instant>,
    pub last_connect_elapsed_ms: Option<u32>,
    pub active_rtt_ms: Option<u32>,
    pub running_tunnel: Arc<Mutex<Option<RunningTunnel>>>,

    pub tx: mpsc::UnboundedSender<AppEvent>,
    pub rx: mpsc::UnboundedReceiver<AppEvent>,

    // UI transient state
    pub server_search: String,
    pub server_filter: ServerFilter,
    pub hide_dead_servers: bool,
    pub renaming_server_id: Option<Uuid>,
    pub rename_input: String,
    pub show_add_uri: bool,
    pub add_uri_input: String,

    pub show_add_sub: bool,
    pub new_sub_url: String,
    pub new_sub_name: String,
    pub new_sub_ua: String,
    pub new_sub_hwid: bool,
    pub new_sub_interval: u32,
    pub sub_updating: HashSet<Uuid>,

    pub new_rule_pattern: String,
    pub new_rule_action: RuleAction,
    pub new_proc_input: String,
    pub show_proc_picker: bool,
    pub proc_picker_search: String,
    pub running_procs: Vec<String>,
    pub show_app_profile_input: bool,
    pub app_profile_rename_mode: bool,
    pub app_profile_name_input: String,

    pub log_search: String,
    pub log_min_level: LogLevel,
    pub log_category_filter: Option<LogCategory>,
    pub selected_log_id: Option<u64>,

    pub ping_running: bool,
    pub ping_stage: String,
    pub ping_done: usize,
    pub ping_total: usize,
    pub auto_select_best_after_ping: bool,
    pub pending_smart_search_after_stop: bool,
    pub ping_cancel: Arc<AtomicBool>,
    pub update_progress: HashMap<ComponentKind, UpdateProgress>,
    pub sub_retry_after: HashMap<Uuid, Instant>,

    pub toast_msg: Option<(String, Instant)>,
    pub mascot: MascotTextures,
    pub dwm_applied: bool,
    pub hwnd_raw: Option<isize>,
    pub tray: Option<AppTray>,
    pub hotkey: Option<HotkeyController>,
    pub power_monitor: Option<PowerMonitor>,
    pub was_connected_before_suspend: bool,
    pub last_resume_handled: Option<Instant>,
    pub last_wall_check: (Instant, std::time::SystemTime),
    pub allow_exit: bool,
    pub last_health_check: Instant,
    pub last_live_rtt_check: Instant,
    pub live_check_running: bool,
    pub live_health_failures: u8,
    pub connected_since: Option<Instant>,
    pub failover_excluded: HashSet<Uuid>,
    pub last_auto_sub_check: Instant,

    // IP check & live traffic counters
    pub direct_ip: Option<IpGeoInfo>,
    pub vpn_ip: Option<IpGeoInfo>,
    pub ip_error: Option<String>,
    pub ip_checking: bool,
    pub ip_check_gen: u64,
    pub last_tun_counters: Option<TunByteCounters>,
    pub session_rx_base: Option<u64>,
    pub session_tx_base: Option<u64>,
    pub rx_bps: f32,
    pub tx_bps: f32,
    pub session_rx: u64,
    pub session_tx: u64,
    pub speed_history: VecDeque<(f32, f32)>,
    pub last_speed_sample: Instant,
}

impl FloweryApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        rt: tokio::runtime::Handle,
        paths: AppPaths,
        logger: AppLogger,
    ) -> Self {
        setup_fonts(&cc.egui_ctx);
        let mut data = load_state(&paths.state_file, &logger);
        data.settings.ensure_app_profiles();
        data.installed_versions = detect_installed_versions(&paths);
        apply_theme(&cc.egui_ctx, data.settings.theme);

        // Если прошлый запуск упал с включённым системным прокси — восстанавливаем сразу
        if paths.sysproxy_backup.exists() {
            logger.warn(
                LogCategory::Proxy,
                "Обнаружен незакрытый бэкап прокси",
                "Восстанавливаем исходные настройки системного прокси после прошлого сбоя",
                None,
            );
            restore_system_proxy(&paths.sysproxy_backup, &logger);
        }

        let is_admin = is_elevated();
        logger.info(
            LogCategory::App,
            "Старт приложения",
            format!(
                "FloweryXray запущен | Админ: {} | Ядро: {} | Режим: {}",
                if is_admin { "да" } else { "нет" },
                data.settings.core.label(),
                data.settings.tunnel_mode.label()
            ),
            None,
        );

        let device = DeviceIdentity::load();
        let (tx, rx) = mpsc::unbounded_channel();

        let running_tunnel = Arc::new(Mutex::new(None));
        let hwnd_raw = cc
            .window_handle()
            .ok()
            .and_then(|h| extract_hwnd(h));
        let tray_hwnd = Arc::new(std::sync::atomic::AtomicIsize::new(hwnd_raw.unwrap_or(0)));

        let tray = match AppTray::new(TrayCallbacks {
            ctx: cc.egui_ctx.clone(),
            hwnd: tray_hwnd,
            sysproxy_backup: paths.sysproxy_backup.clone(),
            running_tunnel: running_tunnel.clone(),
            rt: rt.clone(),
            logger: logger.clone(),
        }) {
            Ok(t) => Some(t),
            Err(e) => {
                logger.warn(LogCategory::Windows, "Трей", "Не удалось создать иконку трея", Some(e));
                None
            }
        };

        let hotkey = match HotkeyController::new(&data.settings.hotkey) {
            Ok(h) => {
                logger.debug(
                    LogCategory::Windows,
                    "Глобальный хоткей",
                    format!("Зарегистрирован: {}", data.settings.hotkey),
                    None,
                );
                Some(h)
            }
            Err(e) => {
                logger.warn(LogCategory::Windows, "Глобальный хоткей", e, None);
                None
            }
        };

        let power_monitor = match PowerMonitor::start(paths.sysproxy_backup.clone(), logger.clone()) {
            Ok(pm) => {
                logger.debug(
                    LogCategory::Windows,
                    "Монитор питания",
                    "Отслеживание сна, пробуждения и завершения сеанса активно",
                    None,
                );
                Some(pm)
            }
            Err(e) => {
                logger.warn(LogCategory::Windows, "Монитор питания", e, None);
                None
            }
        };

        let mut app = Self {
            rt,
            paths,
            logger,
            device,
            data,
            is_admin,
            page: Page::Dashboard,
            phase: ConnectionPhase::Disconnected,
            verify_state: VerifyState::Idle,
            verify_gen: 0,
            connect_gen: Arc::new(AtomicU64::new(0)),
            connect_started: None,
            last_connect_elapsed_ms: None,
            active_rtt_ms: None,
            running_tunnel,
            tx,
            rx,
            server_search: String::new(),
            server_filter: ServerFilter::All,
            hide_dead_servers: false,
            renaming_server_id: None,
            rename_input: String::new(),
            show_add_uri: false,
            add_uri_input: String::new(),
            show_add_sub: false,
            new_sub_url: String::new(),
            new_sub_name: String::new(),
            new_sub_ua: UA_PRESETS[0].1.to_string(),
            new_sub_hwid: true,
            new_sub_interval: 12,
            sub_updating: HashSet::new(),
            new_rule_pattern: String::new(),
            new_rule_action: RuleAction::Direct,
            new_proc_input: String::new(),
            show_proc_picker: false,
            proc_picker_search: String::new(),
            running_procs: Vec::new(),
            show_app_profile_input: false,
            app_profile_rename_mode: false,
            app_profile_name_input: String::new(),
            log_search: String::new(),
            log_min_level: LogLevel::Trace,
            log_category_filter: None,
            selected_log_id: None,
            ping_running: false,
            ping_stage: String::new(),
            ping_done: 0,
            ping_total: 0,
            auto_select_best_after_ping: false,
            pending_smart_search_after_stop: false,
            ping_cancel: Arc::new(AtomicBool::new(false)),
            update_progress: HashMap::new(),
            sub_retry_after: HashMap::new(),
            toast_msg: None,
            mascot: MascotTextures::default(),
            dwm_applied: false,
            hwnd_raw,
            tray,
            hotkey,
            power_monitor,
            was_connected_before_suspend: false,
            last_resume_handled: None,
            last_wall_check: (Instant::now(), std::time::SystemTime::now()),
            allow_exit: false,
            last_health_check: Instant::now(),
            last_live_rtt_check: Instant::now(),
            live_check_running: false,
            live_health_failures: 0,
            connected_since: None,
            failover_excluded: HashSet::new(),
            last_auto_sub_check: Instant::now(),
            direct_ip: None,
            vpn_ip: None,
            ip_error: None,
            ip_checking: false,
            ip_check_gen: 0,
            last_tun_counters: None,
            session_rx_base: None,
            session_tx_base: None,
            rx_bps: 0.0,
            tx_bps: 0.0,
            session_rx: 0,
            session_tx: 0,
            speed_history: VecDeque::with_capacity(64),
            last_speed_sample: Instant::now(),
        };

        // В фоне узнаём реальный внешний IP (без VPN) для сравнения после подключения
        app.check_direct_ip();

        if app.data.settings.auto_connect && app.active_server().is_some() {
            app.logger.info(
                LogCategory::App,
                "Автоподключение",
                "Запуск туннеля по настройке auto_connect",
                None,
            );
            app.start_connect();
        }

        app
    }

    pub fn save(&self) {
        if let Err(e) = save_state(&self.paths.state_file, &self.data, &self.logger) {
            self.logger.error(LogCategory::Config, "Ошибка сохранения", e, None);
        }
    }

    pub fn toast(&mut self, msg: &str) {
        self.toast_msg = Some((msg.to_string(), Instant::now() + Duration::from_secs(3)));
    }

    pub fn error_count_badge(&self) -> Option<String> {
        let count = self
            .logger
            .snapshot()
            .iter()
            .filter(|e| e.level == LogLevel::Error)
            .count();
        (count > 0).then(|| count.to_string())
    }

    pub fn active_server(&self) -> Option<&ServerProfile> {
        let id = self.data.settings.active_server_id?;
        self.data.servers.iter().find(|s| s.id == id)
    }

    pub fn select_server(&mut self, id: Uuid) {
        if let Some(s) = self.data.servers.iter().find(|x| x.id == id) {
            self.data.settings.active_server_id = Some(id);
            self.failover_excluded.clear();
            self.logger.info(
                LogCategory::Ui,
                "Выбран сервер",
                format!("«{}» ({}:{})", s.name, s.address, s.port),
                None,
            );
            self.save();
        }
    }

    pub fn format_uptime(&self) -> Option<String> {
        let since = self.connected_since?;
        if !self.phase.is_connected() {
            return None;
        }
        let secs = since.elapsed().as_secs();
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        let s = secs % 60;
        if h > 0 {
            Some(format!("{h:02}:{m:02}:{s:02}"))
        } else {
            Some(format!("{m:02}:{s:02}"))
        }
    }

    /// Автопереключение на следующий самый быстрый проверенный сервер при обрыве связи.
    fn try_auto_failover(&mut self, reason: &str) {
        if !self.data.settings.auto_failover {
            return;
        }
        if let Some(cur) = self.data.settings.active_server_id {
            self.failover_excluded.insert(cur);
        }
        let next = self
            .data
            .servers
            .iter()
            .filter(|s| {
                !self.failover_excluded.contains(&s.id)
                    && s.last_ping_error.is_none()
                    && s.last_url_ping_ms.is_some_and(|ms| ms <= 2000)
            })
            .min_by_key(|s| s.last_url_ping_ms.unwrap_or(u32::MAX))
            .map(|s| (s.id, s.display_title().to_string(), s.last_url_ping_ms.unwrap_or(0)));

        let Some((next_id, next_name, ms)) = next else {
            self.logger.warn(
                LogCategory::Core,
                "Автопереключение невозможно",
                "Не осталось рабочих серверов — отключаем нерабочий туннель, чтобы вернуть интернет",
                Some(reason.to_string()),
            );
            self.toast("Связь пропала, запасных серверов нет — туннель отключён");
            if self.phase.is_connected() || self.phase.is_busy() {
                self.stop_connect();
            }
            return;
        };

        self.data.settings.active_server_id = Some(next_id);
        self.save();
        self.logger.warn(
            LogCategory::Core,
            "Автопереключение",
            format!("Причина: {reason} → переключаемся на «{next_name}» ({ms} мс)"),
            None,
        );
        self.toast(&format!("Автопереключение: {next_name} ({ms} мс)"));
        self.phase = ConnectionPhase::Disconnected;
        self.start_connect();
    }

    pub fn select_best_server(&mut self) {
        let best = self
            .data
            .servers
            .iter()
            .filter_map(|s| s.best_ping().map(|p| (s.id, s.display_title().to_string(), p)))
            .min_by_key(|x| x.2);
        if let Some((id, name, ms)) = best {
            self.data.settings.active_server_id = Some(id);
            self.save();
            self.toast(&format!("Выбран лучший: {name} ({ms} мс)"));
        } else {
            self.toast("Сначала запусти пинг серверов");
        }
    }

    pub fn toggle_theme(&mut self, ctx: &egui::Context) {
        self.data.settings.theme = match self.data.settings.theme {
            ThemeMode::Dark => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::Dark,
        };
        self.apply_current_theme(ctx);
        self.logger.info(
            LogCategory::Ui,
            "Смена темы",
            format!("Применена тема: {:?}", self.data.settings.theme),
            None,
        );
        self.save();
    }

    pub fn apply_current_theme(&mut self, ctx: &egui::Context) {
        apply_theme(ctx, self.data.settings.theme);
        if let Some(hwnd) = self.hwnd_raw {
            apply_window_glass(hwnd, self.data.settings.theme, &self.logger);
        }
    }

    pub fn apply_hotkey(&mut self, combo: &str) {
        if let Some(hk) = &mut self.hotkey {
            match hk.update(combo) {
                Ok(()) => {
                    self.logger.info(
                        LogCategory::Windows,
                        "Хоткей обновлён",
                        format!("Новый хоткей: {combo}"),
                        None,
                    );
                    self.toast(&format!("Хоткей обновлён: {combo}"));
                }
                Err(e) => {
                    self.logger.error(LogCategory::Windows, "Ошибка хоткея", e.clone(), None);
                    self.toast(&e);
                }
            }
        }
    }

    pub fn toggle_connection(&mut self) {
        self.pending_smart_search_after_stop = false;
        if self.phase.is_connected() || self.phase.is_busy() {
            self.stop_connect();
        } else {
            self.start_connect();
        }
    }

    pub fn start_connect(&mut self) {
        self.pending_smart_search_after_stop = false;
        if self.phase.is_busy() {
            return;
        }
        let Some(server) = self.active_server().cloned() else {
            self.phase = ConnectionPhase::Failed("Сервер не выбран".into());
            self.logger.warn(
                LogCategory::App,
                "Запуск подключения",
                "Сначала выбери сервер в списке «Серверы»",
                None,
            );
            self.page = Page::Servers;
            return;
        };

        let settings = self.data.settings.clone();
        let paths = self.paths.clone();
        let logger = self.logger.clone();
        let tx = self.tx.clone();
        let tunnel_slot = self.running_tunnel.clone();

        self.active_rtt_ms = None;
        self.verify_state = VerifyState::Idle;
        self.connect_started = Some(Instant::now());
        self.phase = ConnectionPhase::CheckingBinaries;
        let my_gen = self.connect_gen.fetch_add(1, Ordering::SeqCst) + 1;
        let connect_gen = self.connect_gen.clone();
        let display_name = server.display_title().to_string();

        self.rt.spawn(async move {
            let is_cancelled = || connect_gen.load(Ordering::SeqCst) != my_gen;

            // Если уже запущено — сперва аккуратно гасим
            {
                let mut g = tunnel_slot.lock().await;
                if let Some(mut old) = g.take() {
                    old.stop(&logger).await;
                    restore_system_proxy(&paths.sysproxy_backup, &logger);
                }
            }
            if is_cancelled() {
                return;
            }

            let tx_phase = tx.clone();
            let cg_phase = connect_gen.clone();
            let on_phase = move |ph: ConnectionPhase| {
                if cg_phase.load(Ordering::SeqCst) == my_gen {
                    let _ = tx_phase.send(AppEvent::Phase(ph));
                }
            };

            match start_tunnel(&server, &settings, &paths, &logger, on_phase).await {
                Ok(running) => {
                    if is_cancelled() {
                        let mut r = running;
                        r.stop(&logger).await;
                        return;
                    }
                    if running.mode == TunnelMode::SystemProxy {
                        let _ = tx.send(AppEvent::Phase(ConnectionPhase::ApplyingProxy));
                        if let Err(e) = enable_system_proxy(running.http_port, &paths.sysproxy_backup, &logger) {
                            let mut r = running;
                            r.stop(&logger).await;
                            if !is_cancelled() {
                                let _ = tx.send(AppEvent::ConnectFailed(e));
                            }
                            return;
                        }
                    }

                    if is_cancelled() {
                        let mut r = running;
                        r.stop(&logger).await;
                        restore_system_proxy(&paths.sysproxy_backup, &logger);
                        return;
                    }

                    // Сразу переводим статус в Connected, а реальную проверку интернета (HTTP 204)
                    // показываем отдельным понятным индикатором без задержки старта!
                    *tunnel_slot.lock().await = Some(running);
                    let _ = tx.send(AppEvent::Connected { gen: my_gen });
                }
                Err(e) => {
                    if is_cancelled() {
                        return;
                    }
                    logger.error(
                        LogCategory::Core,
                        "Не удалось запустить туннель",
                        &e,
                        Some(format!(
                            "Сервер: {} | Ядро: {} | Режим: {}",
                            display_name,
                            server.effective_core(settings.core).label(),
                            settings.tunnel_mode.label()
                        )),
                    );
                    let _ = tx.send(AppEvent::ConnectFailed(e));
                }
            }
        });
    }

    pub fn retry_verify_connection(&mut self) {
        if !self.phase.is_connected() {
            return;
        }
        self.verify_gen = self.verify_gen.wrapping_add(1);
        let gen = self.verify_gen;
        self.verify_state = VerifyState::Checking;
        let socks_port = self.data.settings.socks_port;
        let ping_url = self.data.settings.ping_url.clone();
        let srv_name = self
            .active_server()
            .map(|s| s.display_title().to_string())
            .unwrap_or_else(|| "сервер".into());
        let tx = self.tx.clone();
        let logger = self.logger.clone();
        self.rt.spawn(async move {
            let res = verify_active_proxy(socks_port, &ping_url, Duration::from_secs(5)).await;
            match &res {
                Ok(ms) => {
                    logger.info(
                        LogCategory::Core,
                        "Связь подтверждена",
                        format!("HTTP 204 через «{srv_name}» за {ms} мс"),
                        None,
                    );
                }
                Err(e) => {
                    logger.warn(
                        LogCategory::Core,
                        "Проверка связи не прошла",
                        "Туннель запущен, но тестовый запрос generate_204 не ответил",
                        Some(e.clone()),
                    );
                }
            }
            let _ = tx.send(AppEvent::VerifyResult { gen, result: res });
        });
    }

    pub fn stop_connect(&mut self) {
        self.connect_gen.fetch_add(1, Ordering::SeqCst);
        self.connect_started = None;
        self.verify_state = VerifyState::Idle;
        self.phase = ConnectionPhase::Stopping;
        let logger = self.logger.clone();
        let paths = self.paths.clone();
        let tx = self.tx.clone();
        let tunnel_slot = self.running_tunnel.clone();

        self.rt.spawn(async move {
            let mut g = tunnel_slot.lock().await;
            if let Some(mut running) = g.take() {
                running.stop(&logger).await;
            }
            restore_system_proxy(&paths.sysproxy_backup, &logger);
            let _ = tx.send(AppEvent::Disconnected);
        });
    }

    pub fn kill_stale_processes(&mut self) {
        let count = kill_stale_core_processes(&self.logger);
        restore_system_proxy(&self.paths.sysproxy_backup, &self.logger);
        if count > 0 {
            self.toast(&format!("Остановлено процессов: {count}"));
        } else {
            self.toast("Зависших процессов не найдено");
        }
    }

    pub fn import_manual_uris(&mut self, text: &str) {
        let mut ok_count = 0usize;
        let mut err_count = 0usize;
        for line in text.lines() {
            let l = line.trim();
            if l.is_empty() {
                continue;
            }
            match parse_uri(l, None) {
                Ok(srv) => {
                    self.logger.info(
                        LogCategory::Sub,
                        "Импорт URI",
                        format!("Добавлен сервер «{}» ({}:{})", srv.name, srv.address, srv.port),
                        None,
                    );
                    if self.data.settings.active_server_id.is_none() {
                        self.data.settings.active_server_id = Some(srv.id);
                    }
                    self.data.servers.push(srv);
                    ok_count += 1;
                }
                Err(e) => {
                    err_count += 1;
                    self.logger.error(LogCategory::Sub, "Ошибка импорта URI", e, Some(l.chars().take(80).collect()));
                }
            }
        }
        if ok_count > 0 {
            self.save();
        }
        self.toast(&format!("Импортировано: {ok_count}, ошибок: {err_count}"));
    }

    pub fn add_subscription(&mut self) {
        let url = self.new_sub_url.trim().to_string();
        if url.is_empty() {
            self.toast("Вставь ссылку подписки");
            return;
        }
        let name = if self.new_sub_name.trim().is_empty() {
            "Подписка Telegram".to_string()
        } else {
            self.new_sub_name.trim().to_string()
        };
        let sub = Subscription {
            id: Uuid::new_v4(),
            name,
            url,
            enabled: true,
            user_agent: self.new_sub_ua.clone(),
            send_hwid: self.new_sub_hwid,
            auto_update: true,
            update_interval_hours: self.new_sub_interval.max(1),
            support_url: None,
            user_info: None,
            last_updated: None,
            last_error: None,
            server_count: 0,
        };
        let id = sub.id;
        self.data.subscriptions.push(sub);
        self.new_sub_url.clear();
        self.new_sub_name.clear();
        self.show_add_sub = false;
        self.save();
        self.refresh_subscription(id);
    }

    pub fn refresh_all_subscriptions(&mut self) {
        let ids: Vec<Uuid> = self.data.subscriptions.iter().map(|s| s.id).collect();
        for id in ids {
            self.refresh_subscription(id);
        }
    }

    pub fn refresh_subscription(&mut self, id: Uuid) {
        let Some(sub) = self.data.subscriptions.iter().find(|s| s.id == id).cloned() else {
            return;
        };
        if self.sub_updating.contains(&id) {
            return;
        }
        self.sub_retry_after.remove(&id);
        self.sub_updating.insert(id);

        let device = self.device.clone();
        let logger = self.logger.clone();
        let tx = self.tx.clone();
        let proxy_url = if self.phase.is_connected() && self.data.settings.use_proxy_for_updates {
            Some(format!("http://127.0.0.1:{}", self.data.settings.http_port))
        } else {
            None
        };

        self.rt.spawn(async move {
            let mut res = fetch_subscription(&sub, &device, proxy_url.as_deref(), &logger).await;
            if res.is_err() && proxy_url.is_some() {
                logger.warn(
                    LogCategory::Sub,
                    "Повтор загрузки подписки напрямую",
                    "Запрос через локальный прокси не удался — пробуем напрямую",
                    None,
                );
                res = fetch_subscription(&sub, &device, None, &logger).await;
            }
            let _ = tx.send(AppEvent::SubResult { id, result: res });
        });
    }

    /// Единый умный подбор: быстрый TCP-отсев всех серверов -> HTTP 204 для лучших -> автовыбор #1.
    pub fn start_smart_best_search(&mut self) {
        if self.ping_running || self.data.servers.is_empty() {
            return;
        }
        if self.phase.is_connected() && matches!(self.verify_state, VerifyState::Failed(_)) {
            self.logger.info(
                LogCategory::Ping,
                "Остановка нерабочего туннеля перед подбором",
                "Отключаем зависший туннель, чтобы замерить реальный пинг напрямую",
                None,
            );
            self.pending_smart_search_after_stop = true;
            self.stop_connect();
            return;
        }
        let skip_tcp_prefilter =
            self.phase.is_connected() && self.data.settings.tunnel_mode.is_tun();
        if self.phase.is_connected() {
            self.logger.warn(
                LogCategory::Ping,
                "Замер при активном VPN",
                "Туннель сейчас включён — замер идёт поверх VPN и может завысить задержки/UDP",
                None,
            );
            self.toast("VPN включён — для точного замера лучше отключиться");
        }
        self.failover_excluded.clear();
        self.ping_running = true;
        self.ping_stage = if skip_tcp_prefilter {
            "HTTP 204".into()
        } else {
            "TCP-отсев".into()
        };
        self.ping_done = 0;
        self.ping_total = self.data.servers.len();
        self.auto_select_best_after_ping = true;
        self.ping_cancel = Arc::new(AtomicBool::new(false));
        for s in &mut self.data.servers {
            s.last_tcp_ping_ms = None;
            s.last_url_ping_ms = None;
            s.last_ping_error = None;
        }
        let servers = self.data.servers.clone();
        let settings = self.data.settings.clone();
        let paths = self.paths.clone();
        let cancel = self.ping_cancel.clone();
        let logger = self.logger.clone();
        let tx = self.tx.clone();

        let (ptx, mut prx) = mpsc::unbounded_channel::<PingUpdate>();
        let tx_fwd = tx.clone();
        self.rt.spawn(async move {
            while let Some(u) = prx.recv().await {
                let _ = tx_fwd.send(AppEvent::Ping(u));
            }
        });

        let (stx, mut srx) = mpsc::unbounded_channel::<(String, usize, usize)>();
        let tx_stage = tx.clone();
        self.rt.spawn(async move {
            while let Some((label, _done, total)) = srx.recv().await {
                let _ = tx_stage.send(AppEvent::PingStage { label, total });
            }
        });

        self.rt.spawn(async move {
            run_smart_best_search(
                servers,
                settings,
                paths,
                skip_tcp_prefilter,
                cancel,
                ptx,
                stx,
                logger,
            )
            .await;
            let _ = tx.send(AppEvent::PingFinished);
        });
    }

    pub fn start_ping_single(&mut self, id: Uuid) {
        if self.ping_running {
            return;
        }
        let Some(idx) = self.data.servers.iter().position(|s| s.id == id) else {
            return;
        };
        self.data.servers[idx].last_url_ping_ms = None;
        self.data.servers[idx].last_ping_error = None;
        let server = self.data.servers[idx].clone();
        let label = server.display_title().to_string();

        self.ping_running = true;
        self.ping_stage = format!("Тест: {label}");
        self.ping_done = 0;
        self.ping_total = 1;
        self.auto_select_best_after_ping = false;
        self.ping_cancel = Arc::new(AtomicBool::new(false));

        let settings = self.data.settings.clone();
        let paths = self.paths.clone();
        let logger = self.logger.clone();
        let tx = self.tx.clone();
        let cancel = self.ping_cancel.clone();

        let (ptx, mut prx) = mpsc::unbounded_channel::<PingUpdate>();
        let tx_fwd = tx.clone();
        self.rt.spawn(async move {
            while let Some(u) = prx.recv().await {
                let _ = tx_fwd.send(AppEvent::Ping(u));
            }
        });

        self.rt.spawn(async move {
            run_ping_batch(vec![server], settings, paths, PingMode::UrlTest, cancel, ptx, logger).await;
            let _ = tx.send(AppEvent::PingFinished);
        });
    }

    pub fn start_ping(&mut self, mode: PingMode) {
        if self.ping_running || self.data.servers.is_empty() {
            return;
        }
        self.ping_running = true;
        self.ping_stage = mode.label().to_string();
        self.ping_done = 0;
        self.ping_total = self.data.servers.len();
        self.auto_select_best_after_ping = false;
        self.ping_cancel = Arc::new(AtomicBool::new(false));
        // Сбрасываем старые результаты выбранного режима, чтобы ошибки не смешивались со старыми цифрами
        for s in &mut self.data.servers {
            match mode {
                PingMode::Tcp => s.last_tcp_ping_ms = None,
                PingMode::UrlTest => s.last_url_ping_ms = None,
            }
            s.last_ping_error = None;
        }
        let servers = self.data.servers.clone();
        let settings = self.data.settings.clone();
        let paths = self.paths.clone();
        let cancel = self.ping_cancel.clone();
        let logger = self.logger.clone();
        let tx = self.tx.clone();

        let (ptx, mut prx) = mpsc::unbounded_channel::<PingUpdate>();
        let tx_fwd = tx.clone();
        self.rt.spawn(async move {
            while let Some(u) = prx.recv().await {
                let _ = tx_fwd.send(AppEvent::Ping(u));
            }
        });

        self.rt.spawn(async move {
            run_ping_batch(servers, settings, paths, mode, cancel, ptx, logger).await;
            let _ = tx.send(AppEvent::PingFinished);
        });
    }

    pub fn cancel_ping(&mut self) {
        self.ping_cancel.store(true, Ordering::Relaxed);
        self.ping_running = false;
    }

    pub fn check_direct_ip(&mut self) {
        if self.ip_checking {
            return;
        }
        self.ip_checking = true;
        self.ip_error = None;
        self.ip_check_gen = self.ip_check_gen.wrapping_add(1);
        let gen = self.ip_check_gen;
        let tx = self.tx.clone();
        let logger = self.logger.clone();
        self.rt.spawn(async move {
            let res = fetch_ip_geo(None).await;
            match &res {
                Ok(info) => {
                    logger.debug(
                        LogCategory::App,
                        "Внешний IP (без VPN)",
                        format!("{} ({})", info.ip, info.country),
                        None,
                    );
                }
                Err(e) => {
                    logger.warn(LogCategory::App, "Проверка IP (без VPN)", e, None);
                }
            }
            let _ = tx.send(AppEvent::DirectIp { gen, result: res });
        });
    }

    pub fn check_vpn_ip(&mut self) {
        if !self.phase.is_connected() {
            return;
        }
        self.ip_checking = true;
        self.ip_error = None;
        self.ip_check_gen = self.ip_check_gen.wrapping_add(1);
        let gen = self.ip_check_gen;
        let port = self.data.settings.socks_port;
        let tx = self.tx.clone();
        let logger = self.logger.clone();
        self.rt.spawn(async move {
            let res = fetch_ip_geo(Some(port)).await;
            match &res {
                Ok(info) => {
                    logger.info(
                        LogCategory::Core,
                        "Внешний IP через VPN",
                        format!("{} ({})", info.ip, info.country),
                        None,
                    );
                }
                Err(e) => {
                    logger.warn(LogCategory::Core, "Проверка IP через VPN", e, None);
                }
            }
            let _ = tx.send(AppEvent::VpnIp { gen, result: res });
        });
    }

    pub fn sort_servers_by_ping(&mut self) {
        self.data.servers.sort_by_key(|s| {
            let fav_rank = if s.favorite { 0u8 } else { 1u8 };
            if let Some(u) = s.last_url_ping_ms {
                (fav_rank, 0u8, u)
            } else if s.last_ping_error.is_some() {
                (fav_rank, 2u8, u32::MAX)
            } else if let Some(t) = s.last_tcp_ping_ms {
                (fav_rank, 1u8, t)
            } else {
                (fav_rank, 2u8, u32::MAX)
            }
        });
        self.logger.trace(LogCategory::Ui, "Сортировка", "Серверы отсортированы (избранное и пинг)");
        self.save();
    }

    pub fn download_all_components(&mut self) {
        for kind in [
            ComponentKind::Xray,
            ComponentKind::SingBox,
            ComponentKind::Tun2Proxy,
            ComponentKind::GeoData,
        ] {
            self.start_download_component(kind);
        }
    }

    pub fn start_download_component(&mut self, kind: ComponentKind) {
        if self.update_progress.get(&kind).is_some_and(|p| !p.done) {
            return;
        }
        let proxy_url = if self.phase.is_connected() && self.data.settings.use_proxy_for_updates {
            Some(format!("http://127.0.0.1:{}", self.data.settings.http_port))
        } else {
            None
        };
        let paths = self.paths.clone();
        let logger = self.logger.clone();
        let tx = self.tx.clone();

        let (utx, mut urx) = mpsc::unbounded_channel::<UpdateProgress>();
        let tx_fwd = tx.clone();
        self.rt.spawn(async move {
            while let Some(p) = urx.recv().await {
                let _ = tx_fwd.send(AppEvent::Update(p));
            }
        });

        self.update_progress.insert(
            kind,
            UpdateProgress {
                component: kind,
                status: "Подготовка…".into(),
                downloaded: 0,
                total: None,
                done: false,
                error: None,
                installed_version: None,
            },
        );

        self.rt.spawn(async move {
            let _ = download_component(kind, paths, proxy_url, utx, logger).await;
        });
    }

    pub fn build_diagnostic_report(&self) -> String {
        let srv = self
            .active_server()
            .map(|s| format!("{} ({} · {}:{})", s.name, s.subtitle(), s.address, s.port))
            .unwrap_or_else(|| "не выбран".into());
        let meta = format!(
            "OS: Windows {}\nAdmin: {}\nCore: {}\nMode: {}\nPhase: {}\nActive Server: {}\nInstalled Xray: {:?}\nInstalled sing-box: {:?}\nInstalled tun2proxy: {:?}",
            self.device.os_version,
            self.is_admin,
            self.data.settings.core.label(),
            self.data.settings.tunnel_mode.label(),
            self.phase.label(),
            srv,
            self.data.installed_versions.xray,
            self.data.installed_versions.sing_box,
            self.data.installed_versions.tun2proxy
        );
        self.logger.build_report(&meta)
    }

    fn process_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                AppEvent::Phase(ph) => self.phase = ph,
                AppEvent::Connected { gen } => {
                    if gen != self.connect_gen.load(Ordering::SeqCst) {
                        continue;
                    }
                    let elapsed_ms = self
                        .connect_started
                        .map(|t| t.elapsed().as_millis() as u64);
                    self.connect_started = None;
                    self.last_connect_elapsed_ms = elapsed_ms.map(|m| m.min(u32::MAX as u64) as u32);
                    self.phase = ConnectionPhase::Connected;
                    self.active_rtt_ms = None;
                    self.connected_since = Some(Instant::now());
                    self.last_live_rtt_check = Instant::now();
                    self.live_health_failures = 0;
                    self.vpn_ip = None;
                    self.ip_error = None;
                    self.last_tun_counters = None;
                    self.session_rx_base = None;
                    self.session_tx_base = None;
                    self.rx_bps = 0.0;
                    self.tx_bps = 0.0;
                    self.session_rx = 0;
                    self.session_tx = 0;
                    self.speed_history.clear();
                    self.last_speed_sample = Instant::now();
                    if let Some(ms) = elapsed_ms {
                        self.logger.info(
                            LogCategory::Core,
                            "Туннель готов",
                            format!("Поднят за {:.2} сек — проверяем доступ в интернет", ms as f32 / 1000.0),
                            None,
                        );
                    }
                    self.update_tray();
                    self.toast("Туннель поднят — проверяем связь…");
                    self.retry_verify_connection();
                    self.check_vpn_ip();
                }
                AppEvent::DirectIp { gen, result } => {
                    if gen == self.ip_check_gen {
                        self.ip_checking = false;
                    }
                    if !self.phase.is_connected() {
                        match result {
                            Ok(info) => {
                                self.direct_ip = Some(info);
                                self.ip_error = None;
                            }
                            Err(e) => {
                                if gen == self.ip_check_gen {
                                    self.ip_error = Some(e);
                                }
                            }
                        }
                    }
                }
                AppEvent::VpnIp { gen, result } => {
                    if gen == self.ip_check_gen {
                        self.ip_checking = false;
                    }
                    if self.phase.is_connected() {
                        match result {
                            Ok(info) => {
                                self.vpn_ip = Some(info);
                                self.ip_error = None;
                            }
                            Err(e) => {
                                if gen == self.ip_check_gen {
                                    self.ip_error = Some(e);
                                }
                            }
                        }
                    }
                }
                AppEvent::VerifyResult { gen, result } => {
                    if !self.phase.is_connected() || gen != self.verify_gen {
                        continue;
                    }
                    match result {
                        Ok(ms) => {
                            self.active_rtt_ms = Some(ms);
                            self.verify_state = VerifyState::Ok(ms);
                            self.live_health_failures = 0;
                        }
                        Err(e) => {
                            self.active_rtt_ms = None;
                            self.verify_state = VerifyState::Failed(e);
                            self.live_health_failures = 1;
                            self.last_live_rtt_check = Instant::now()
                                .checked_sub(Duration::from_secs(12))
                                .unwrap_or_else(Instant::now);
                        }
                    }
                    self.update_tray();
                }
                AppEvent::LiveHealthResult(rtt_ms) => {
                    self.live_check_running = false;
                    if !self.phase.is_connected() {
                        continue;
                    }
                    match rtt_ms {
                        Some(ms) => {
                            self.active_rtt_ms = Some(ms);
                            self.verify_state = VerifyState::Ok(ms);
                            self.live_health_failures = 0;
                        }
                        None => {
                            self.live_health_failures = self.live_health_failures.saturating_add(1);
                            self.verify_state = VerifyState::Failed("Сервер не ответил на HTTP 204".into());
                            self.logger.warn(
                                LogCategory::Core,
                                "Контроль связи",
                                format!(
                                    "Не удалось получить HTTP 204 ({}/2)",
                                    self.live_health_failures
                                ),
                                None,
                            );
                            if self.live_health_failures >= 2 && self.data.settings.auto_failover {
                                self.live_health_failures = 0;
                                self.try_auto_failover("2 неудачных проверки связи подряд");
                            }
                        }
                    }
                }
                AppEvent::Disconnected => {
                    self.phase = ConnectionPhase::Disconnected;
                    self.verify_state = VerifyState::Idle;
                    self.connect_started = None;
                    self.last_connect_elapsed_ms = None;
                    self.active_rtt_ms = None;
                    self.connected_since = None;
                    self.live_health_failures = 0;
                    self.failover_excluded.clear();
                    self.vpn_ip = None;
                    self.ip_error = None;
                    self.rx_bps = 0.0;
                    self.tx_bps = 0.0;
                    self.last_tun_counters = None;
                    self.update_tray();
                    if self.pending_smart_search_after_stop {
                        self.pending_smart_search_after_stop = false;
                        self.start_smart_best_search();
                    }
                }
                AppEvent::ConnectFailed(msg) => {
                    self.connect_started = None;
                    self.verify_state = VerifyState::Idle;
                    self.phase = ConnectionPhase::Failed(msg.clone());
                    self.active_rtt_ms = None;
                    self.update_tray();
                    self.toast("Не удалось подключиться — проверь детали на главном экране");
                }
                AppEvent::SubResult { id, result } => {
                    self.sub_updating.remove(&id);
                    let mut toast_text: Option<String> = None;
                    let mut should_save = false;
                    if let Some(sub) = self.data.subscriptions.iter_mut().find(|s| s.id == id) {
                        match result {
                            Ok(res) => {
                                if let Some(t) = res.title {
                                    sub.name = t;
                                }
                                let sub_name = sub.name.clone();
                                sub.user_info = res.user_info;
                                if let Some(h) = res.update_interval_hours {
                                    sub.update_interval_hours = h;
                                }
                                sub.support_url = res.support_url;
                                sub.last_updated = Some(Utc::now());
                                sub.last_error = None;
                                sub.server_count = res.servers.len();

                                let old_active = self.data.settings.active_server_id;
                                let old_active_name = old_active.and_then(|aid| {
                                    self.data.servers.iter().find(|s| s.id == aid).map(|s| s.name.clone())
                                });

                                // Сохраняем избранное, пользовательские имена и выбранное ядро при обновлении подписки
                                let mut saved_meta: HashMap<String, (bool, Option<String>, Option<crate::core::models::CoreKind>)> = HashMap::new();
                                for s in self.data.servers.iter().filter(|s| s.subscription_id == Some(id)) {
                                    saved_meta.insert(s.name.clone(), (s.favorite, s.custom_name.clone(), s.core_override));
                                }

                                self.data.servers.retain(|s| s.subscription_id != Some(id));
                                let mut new_servers = res.servers;
                                for s in &mut new_servers {
                                    if let Some((fav, cname, cov)) = saved_meta.get(&s.name) {
                                        s.favorite = *fav;
                                        s.custom_name = cname.clone();
                                        s.core_override = *cov;
                                    }
                                }
                                let first_new_id = new_servers.first().map(|s| s.id);
                                self.data.servers.extend(new_servers);

                                if let Some(name) = old_active_name {
                                    if let Some(m) = self.data.servers.iter().find(|s| s.name == name) {
                                        self.data.settings.active_server_id = Some(m.id);
                                    }
                                }
                                if self.data.settings.active_server_id.is_none()
                                    || !self.data.servers.iter().any(|s| Some(s.id) == self.data.settings.active_server_id)
                                {
                                    self.data.settings.active_server_id = first_new_id;
                                }
                                should_save = true;
                                self.sub_retry_after.remove(&id);
                                toast_text = Some(format!("Подписка «{sub_name}» обновлена"));
                            }
                            Err(e) => {
                                sub.last_error = Some(e);
                                should_save = true;
                                self.sub_retry_after
                                    .insert(id, Instant::now() + Duration::from_secs(20 * 60));
                                self.logger.debug(
                                    LogCategory::Sub,
                                    "Пауза автообновления подписки",
                                    "Следующая автопопытка через 20 мин",
                                    None,
                                );
                                toast_text = Some("Ошибка обновления подписки".into());
                            }
                        }
                    }
                    if should_save {
                        self.save();
                    }
                    if let Some(t) = toast_text {
                        self.toast(&t);
                    }
                }
                AppEvent::PingStage { label, total } => {
                    self.ping_stage = label;
                    self.ping_done = 0;
                    self.ping_total = total;
                }
                AppEvent::Ping(u) => {
                    self.ping_done = (self.ping_done + 1).min(self.ping_total);
                    if let Some(s) = self.data.servers.iter_mut().find(|x| x.id == u.server_id) {
                        match u.mode {
                            PingMode::Tcp => s.last_tcp_ping_ms = u.ms,
                            PingMode::UrlTest => s.last_url_ping_ms = u.ms,
                        }
                        s.last_ping_error = u.error;
                    }
                }
                AppEvent::PingFinished => {
                    self.ping_running = false;
                    self.ping_stage.clear();
                    let was_smart = self.auto_select_best_after_ping;
                    self.auto_select_best_after_ping = false;
                    let cancelled = self.ping_cancel.load(Ordering::Relaxed);
                    if self.data.settings.auto_sort_by_ping || was_smart {
                        self.sort_servers_by_ping();
                    } else {
                        self.save();
                    }
                    if was_smart && !cancelled {
                        if let Some(best) = self.data.servers.iter().find(|s| s.last_url_ping_ms.is_some()) {
                            let best_id = best.id;
                            let best_name = best.display_title().to_string();
                            let url_ms = best.last_url_ping_ms.unwrap_or(0);
                            let tcp_ms = best.last_tcp_ping_ms;
                            self.data.settings.active_server_id = Some(best_id);
                            self.save();
                            let msg = match tcp_ms {
                                Some(t) => format!("Лучший: {best_name} — {url_ms} мс (TCP {t} мс)"),
                                None => format!("Лучший: {best_name} — {url_ms} мс"),
                            };
                            self.logger.info(LogCategory::Ping, "Автовыбор лучшего", &msg, None);
                            self.toast(&msg);
                        } else {
                            self.toast("Ни один сервер не ответил на HTTP 204");
                        }
                    } else {
                        self.toast("Проверка пинга завершена");
                    }
                }
                AppEvent::Update(p) => {
                    let done = p.done;
                    let kind = p.component;
                    let ok = p.error.is_none();
                    self.update_progress.insert(kind, p);
                    if done && ok {
                        self.data.installed_versions = detect_installed_versions(&self.paths);
                        self.save();
                        self.toast(&format!("{} обновлён", kind.label()));
                    }
                }
                AppEvent::ResumeReconnect { gen } => {
                    if gen == self.connect_gen.load(Ordering::SeqCst)
                        && self.active_server().is_some()
                    {
                        self.logger.info(
                            LogCategory::Core,
                            "Восстановление после сна",
                            "Перезапускаем туннель после пробуждения Windows",
                            None,
                        );
                        self.start_connect();
                    }
                }
                AppEvent::Toast(t) => self.toast(&t),
            }
            ctx.request_repaint();
        }
    }

    fn poll_system_inputs(&mut self, ctx: &egui::Context) {
        let mut tray_cmds = Vec::new();
        if let Some(tray) = &self.tray {
            while let Some(cmd) = tray.poll_command() {
                tray_cmds.push(cmd);
            }
        }
        for cmd in tray_cmds {
            match cmd {
                TrayCommand::ShowWindow => {
                    if let Some(hwnd) = self.hwnd_raw {
                        show_and_focus_window(hwnd);
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                TrayCommand::ToggleConnect => {
                    self.logger.info(LogCategory::Windows, "Трей", "Переключение подключения из трея", None);
                    self.toggle_connection();
                }
                TrayCommand::OpenLogs => {
                    self.page = Page::Logs;
                    if let Some(hwnd) = self.hwnd_raw {
                        show_and_focus_window(hwnd);
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                TrayCommand::Quit => {
                    self.allow_exit = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }

        if let Some(hk) = &self.hotkey {
            if hk.poll_triggered() {
                self.logger.info(
                    LogCategory::Windows,
                    "Глобальный хоткей",
                    format!("Нажата комбинация {}", self.data.settings.hotkey),
                    None,
                );
                self.toggle_connection();
                ctx.request_repaint();
            }
        }

        // Монитор сна / пробуждения Windows (плюс запасной детектор скачка времени для Modern Standby)
        let mut power_events = self
            .power_monitor
            .as_ref()
            .map(PowerMonitor::poll)
            .unwrap_or_default();

        let (prev_mono, prev_wall) = self.last_wall_check;
        let mono_elapsed = prev_mono.elapsed();
        if mono_elapsed >= Duration::from_secs(2) {
            let now_wall = std::time::SystemTime::now();
            if let Ok(wall_elapsed) = now_wall.duration_since(prev_wall) {
                if wall_elapsed > mono_elapsed + Duration::from_secs(15) {
                    power_events.push(PowerEvent::Resume);
                }
            }
            self.last_wall_check = (Instant::now(), now_wall);
        }

        for pev in power_events {
            match pev {
                PowerEvent::Suspend => {
                    self.was_connected_before_suspend =
                        self.phase.is_connected() || self.phase.is_busy();
                    self.logger.info(
                        LogCategory::Windows,
                        "Сон Windows",
                        if self.was_connected_before_suspend {
                            "ПК уходит в сон — запоминаем активное подключение и сбрасываем системный прокси"
                        } else {
                            "ПК уходит в сон"
                        },
                        None,
                    );
                    if self.paths.sysproxy_backup.exists() {
                        restore_system_proxy(&self.paths.sysproxy_backup, &self.logger);
                    }
                }
                PowerEvent::Resume => {
                    let recently = self
                        .last_resume_handled
                        .is_some_and(|t| t.elapsed() < Duration::from_secs(5));
                    if recently {
                        continue;
                    }
                    self.last_resume_handled = Some(Instant::now());
                    if self.was_connected_before_suspend || self.phase.is_connected() {
                        self.was_connected_before_suspend = false;
                        self.logger.info(
                            LogCategory::Windows,
                            "Пробуждение Windows",
                            "Ждём 1.5 сек стабилизации сети и переподключаем туннель",
                            None,
                        );
                        self.toast("Выход из сна — восстанавливаем связь…");
                        let my_gen = self.connect_gen.load(Ordering::SeqCst);
                        let cg = self.connect_gen.clone();
                        let tx = self.tx.clone();
                        self.rt.spawn(async move {
                            tokio::time::sleep(Duration::from_millis(1500)).await;
                            if cg.load(Ordering::SeqCst) == my_gen {
                                let _ = tx.send(AppEvent::ResumeReconnect { gen: my_gen });
                            }
                        });
                        ctx.request_repaint();
                    }
                }
                PowerEvent::SessionEnding => {
                    self.logger.info(
                        LogCategory::Windows,
                        "Завершение сеанса",
                        "Windows завершает работу — системный прокси восстановлен",
                        None,
                    );
                }
            }
        }
    }

    fn update_tray(&mut self) {
        let status = match &self.phase {
            ConnectionPhase::Connected => TrayStatus::Connected,
            ConnectionPhase::Failed(_) => TrayStatus::Error,
            ph if ph.is_busy() => TrayStatus::Connecting,
            _ => TrayStatus::Disconnected,
        };
        let tip = match (&self.phase, &self.verify_state) {
            (ConnectionPhase::Connected, VerifyState::Checking) => {
                "FloweryXray — Туннель запущен, проверка связи…".into()
            }
            (ConnectionPhase::Connected, VerifyState::Ok(ms)) => {
                format!("FloweryXray — Подключено ({ms} мс)")
            }
            (ConnectionPhase::Connected, VerifyState::Failed(_)) => {
                "FloweryXray — Туннель запущен, сервер не отвечает".into()
            }
            _ => format!("FloweryXray — {}", self.phase.label()),
        };
        if let Some(tray) = &mut self.tray {
            tray.set_status(status, &tip);
        }
    }
}

impl eframe::App for FloweryApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // Полностью прозрачный фон, чтобы просвечивал нативный Windows DWM Acrylic/Mica
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // Применяем Liquid Glass нативный DWM blur один раз, когда окно создано
        if !self.dwm_applied {
            if self.hwnd_raw.is_none() {
                self.hwnd_raw = frame.window_handle().ok().and_then(|h| extract_hwnd(h));
            }
            if let Some(hwnd) = self.hwnd_raw {
                if let Some(tray) = &self.tray {
                    tray.set_hwnd(hwnd);
                }
                apply_window_glass(hwnd, self.data.settings.theme, &self.logger);
                self.dwm_applied = true;
            }
        }

        // Перехват закрытия -> сворачивание в трей (через Win32 SW_HIDE, чтобы не ломать цикл событий)
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.data.settings.close_to_tray && !self.allow_exit && self.tray.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                if let Some(hwnd) = self.hwnd_raw {
                    hide_window(hwnd);
                } else {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                }
                self.logger.trace(LogCategory::Windows, "Трей", "Окно свёрнуто в трей");
            } else {
                // Синхронная зачистка при окончательном выходе
                restore_system_proxy(&self.paths.sysproxy_backup, &self.logger);
                let slot = self.running_tunnel.clone();
                let logger = self.logger.clone();
                self.rt.block_on(async move {
                    if let Some(mut t) = slot.lock().await.take() {
                        t.stop(&logger).await;
                    }
                });
            }
        }

        self.process_events(ctx);
        self.poll_system_inputs(ctx);

        // Периодическая проверка живости процесса ядра (раз в 1.5 сек)
        if self.phase.is_connected() && self.last_health_check.elapsed() >= Duration::from_millis(1500) {
            self.last_health_check = Instant::now();
            let dead_err = self
                .running_tunnel
                .try_lock()
                .ok()
                .and_then(|mut g| g.as_mut().and_then(|t| t.try_check_alive()));
            if let Some(err) = dead_err {
                self.logger.error(LogCategory::Core, "Сбой процесса ядра", &err, None);
                restore_system_proxy(&self.paths.sysproxy_backup, &self.logger);
                self.connected_since = None;
                self.active_rtt_ms = None;
                if self.data.settings.auto_failover {
                    self.try_auto_failover(&err);
                } else {
                    self.phase = ConnectionPhase::Failed(err);
                    self.update_tray();
                }
            }
        }

        // Живой замер скорости и трафика TUN-адаптера (раз в 1 сек, нативно через GetIfTable2)
        if self.phase.is_connected()
            && self.data.settings.tunnel_mode.is_tun()
            && self.last_speed_sample.elapsed() >= Duration::from_secs(1)
        {
            let dt = self.last_speed_sample.elapsed().as_secs_f32().max(0.2);
            self.last_speed_sample = Instant::now();
            if let Some(cur) = read_tun_counters(&self.data.settings.tun_interface_name) {
                let base_rx = *self.session_rx_base.get_or_insert(cur.rx_bytes);
                let base_tx = *self.session_tx_base.get_or_insert(cur.tx_bytes);
                self.session_rx = cur.rx_bytes.saturating_sub(base_rx);
                self.session_tx = cur.tx_bytes.saturating_sub(base_tx);
                if let Some(prev) = self.last_tun_counters {
                    let drx = cur.rx_bytes.saturating_sub(prev.rx_bytes) as f32 / dt;
                    let dtx = cur.tx_bytes.saturating_sub(prev.tx_bytes) as f32 / dt;
                    self.rx_bps = drx;
                    self.tx_bps = dtx;
                    if self.speed_history.len() >= 60 {
                        self.speed_history.pop_front();
                    }
                    self.speed_history.push_back((drx, dtx));
                }
                self.last_tun_counters = Some(cur);
            }
        }

        // Живой контроль связи (раз в 20 сек) — обновляет RTT и запускает автопереключение при обрыве
        if self.phase.is_connected()
            && !self.live_check_running
            && self.last_live_rtt_check.elapsed() >= Duration::from_secs(20)
        {
            self.last_live_rtt_check = Instant::now();
            self.live_check_running = true;
            let socks_port = self.data.settings.socks_port;
            let ping_url = self.data.settings.ping_url.clone();
            let tx_live = self.tx.clone();
            self.rt.spawn(async move {
                let res = verify_active_proxy(socks_port, &ping_url, Duration::from_secs(5))
                    .await
                    .ok();
                let _ = tx_live.send(AppEvent::LiveHealthResult(res));
            });
        }

        // Проверка фонового автообновления подписок (раз в 60 сек)
        if self.last_auto_sub_check.elapsed() >= Duration::from_secs(60) {
            self.last_auto_sub_check = Instant::now();
            let now = Utc::now();
            let due: Vec<Uuid> = self
                .data
                .subscriptions
                .iter()
                .filter(|s| {
                    s.enabled
                        && s.auto_update
                        && !self
                            .sub_retry_after
                            .get(&s.id)
                            .is_some_and(|until| Instant::now() < *until)
                        && s.last_updated
                            .map(|t| (now - t).num_hours() >= s.update_interval_hours as i64)
                            .unwrap_or(false)
                })
                .map(|s| s.id)
                .collect();
            for id in due {
                self.refresh_subscription(id);
            }
        }

        let p = Palette::for_mode(self.data.settings.theme);

        // Левый сайдбар
        crate::ui::sidebar::render_sidebar(self, ctx, &p);

        // Основная область со спокойным дымчатым фоном поверх нативного DWM Acrylic/Mica
        let main_frame = egui::Frame::new()
            .fill(p.main_bg)
            .inner_margin(egui::Margin::same(20));

        egui::CentralPanel::default().frame(main_frame).show(ctx, |ui| {
            match self.page {
                Page::Dashboard => crate::ui::dashboard::render_dashboard(self, ui, &p),
                Page::Servers => crate::ui::servers::render_servers(self, ui, &p),
                Page::Subscriptions => crate::ui::subscriptions::render_subscriptions(self, ui, &p),
                Page::Routing => crate::ui::routing::render_routing(self, ui, &p),
                Page::Logs => crate::ui::logs::render_logs(self, ui, &p),
                Page::Settings => crate::ui::settings::render_settings(self, ctx, ui, &p),
            }

            // Компактный toast внизу справа
            if let Some((msg, until)) = self.toast_msg.clone() {
                if Instant::now() < until {
                    let rect = ui.max_rect();
                    let pos = egui::pos2(rect.right() - 16.0, rect.bottom() - 16.0);
                    egui::Area::new(egui::Id::new("toast_area"))
                        .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-20.0, -20.0))
                        .show(ctx, |ui| {
                            egui::Frame::new()
                                .fill(p.raised_bg)
                                .stroke(egui::Stroke::new(1.0_f32, p.hairline_strong))
                                .corner_radius(egui::CornerRadius::same(8))
                                .inner_margin(egui::Margin::symmetric(12, 8))
                                .show(ui, |ui| {
                                    ui.label(egui::RichText::new(msg).size(12.5).color(p.text_primary));
                                });
                        });
                    let _ = pos;
                } else {
                    self.toast_msg = None;
                }
            }
        });

        // Плавный опрос событий и анимации дуги при подключении без лишней нагрузки на CPU
        let repaint_ms = if self.phase.is_busy()
            || matches!(self.verify_state, VerifyState::Checking)
            || self.ping_running
            || !self.update_progress.is_empty()
        {
            60
        } else {
            400
        };
        ctx.request_repaint_after(Duration::from_millis(repaint_ms));
    }
}
