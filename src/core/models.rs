use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum CoreKind {
    Xray,
    SingBox,
}

impl CoreKind {
    pub fn label(self) -> &'static str {
        match self {
            CoreKind::Xray => "Xray",
            CoreKind::SingBox => "sing-box",
        }
    }

    pub fn exe_name(self) -> &'static str {
        if cfg!(windows) {
            match self {
                CoreKind::Xray => "xray.exe",
                CoreKind::SingBox => "sing-box.exe",
            }
        } else {
            match self {
                CoreKind::Xray => "xray",
                CoreKind::SingBox => "sing-box",
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum TunnelMode {
    TunNative,
    Tun2Proxy,
    SystemProxy,
}

impl TunnelMode {
    pub fn label(self) -> &'static str {
        match self {
            TunnelMode::TunNative => "TUN (нативный)",
            TunnelMode::Tun2Proxy => "TUN (tun2proxy)",
            TunnelMode::SystemProxy => "Системный прокси",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            TunnelMode::TunNative => "TUN",
            TunnelMode::Tun2Proxy => "TUN2",
            TunnelMode::SystemProxy => "Proxy",
        }
    }

    pub fn is_tun(self) -> bool {
        matches!(self, TunnelMode::TunNative | TunnelMode::Tun2Proxy)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum RoutingPreset {
    AllVpn,
    BypassRuLan,
    ProxyListOnly,
}

impl RoutingPreset {
    pub fn label(self) -> &'static str {
        match self {
            RoutingPreset::AllVpn => "Весь трафик через VPN",
            RoutingPreset::BypassRuLan => "Обход РФ и LAN",
            RoutingPreset::ProxyListOnly => "Только список прокси",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum RuleAction {
    Direct,
    Proxy,
    Block,
}

impl RuleAction {
    pub fn label(self) -> &'static str {
        match self {
            RuleAction::Direct => "Напрямую",
            RuleAction::Proxy => "Через VPN",
            RuleAction::Block => "Блокировать",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RoutingRule {
    pub id: Uuid,
    pub enabled: bool,
    /// Пример: "domain:example.com", "full:ya.ru", "ip:1.1.1.1/32", "geosite:youtube"
    pub pattern: String,
    pub action: RuleAction,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppProfile {
    pub id: Uuid,
    pub name: String,
    pub processes: Vec<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Protocol {
    Vless,
    Vmess,
    Trojan,
    Shadowsocks,
    Hysteria2,
    RawJson,
}

impl Protocol {
    pub fn label(self) -> &'static str {
        match self {
            Protocol::Vless => "VLESS",
            Protocol::Vmess => "VMess",
            Protocol::Trojan => "Trojan",
            Protocol::Shadowsocks => "SS",
            Protocol::Hysteria2 => "Hysteria2",
            Protocol::RawJson => "JSON",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerProfile {
    pub id: Uuid,
    pub subscription_id: Option<Uuid>,
    pub name: String,
    #[serde(default)]
    pub custom_name: Option<String>,
    #[serde(default)]
    pub favorite: bool,
    pub protocol: Protocol,
    pub address: String,
    pub port: u16,
    /// Оригинальный URI (если пришёл ссылкой)
    pub raw_uri: Option<String>,
    /// Полный JSON-объект (если подписка отдала готовый конфиг Xray/sing-box)
    pub raw_json: Option<serde_json::Value>,
    /// Разобранные параметры для генерации конфига под Xray И sing-box
    pub transport: String,
    pub security: String,
    pub uuid_or_pass: Option<String>,
    pub sni: Option<String>,
    pub host: Option<String>,
    pub path: Option<String>,
    pub fingerprint: Option<String>,
    pub public_key: Option<String>,
    pub short_id: Option<String>,
    pub flow: Option<String>,
    pub alpn: Vec<String>,
    pub service_name: Option<String>,
    pub cipher: Option<String>,
    pub alter_id: u32,
    pub obfs: Option<String>,
    pub obfs_password: Option<String>,
    pub insecure: bool,
    /// Переопределение ядра только для этого сервера
    pub core_override: Option<CoreKind>,
    /// Последний пинг (TCP / HTTP 204)
    pub last_tcp_ping_ms: Option<u32>,
    pub last_url_ping_ms: Option<u32>,
    pub last_ping_error: Option<String>,
}

impl ServerProfile {
    pub fn display_title(&self) -> &str {
        self.custom_name
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&self.name)
    }

    pub fn best_ping(&self) -> Option<u32> {
        self.last_url_ping_ms.or(self.last_tcp_ping_ms)
    }

    pub fn effective_core(&self, global: CoreKind) -> CoreKind {
        if let Some(c) = self.core_override {
            return c;
        }
        // Если это raw JSON-конфиг Xray — логичнее по умолчанию Xray, иначе глобальное ядро
        if self.protocol == Protocol::RawJson {
            if let Some(v) = &self.raw_json {
                if v.get("outbounds").and_then(|o| o.as_array()).is_some() {
                    if let Some(first) = v["outbounds"].as_array().and_then(|a| a.first()) {
                        if first.get("type").is_some() && first.get("protocol").is_none() {
                            return CoreKind::SingBox;
                        }
                    }
                    return CoreKind::Xray;
                }
            }
        }
        global
    }

    pub fn subtitle(&self) -> String {
        let mut parts = vec![self.protocol.label().to_string()];
        if !self.transport.is_empty() && self.transport != "raw" {
            parts.push(self.transport.to_uppercase());
        }
        if !self.security.is_empty() && self.security != "none" {
            parts.push(self.security.to_uppercase());
        }
        if self.raw_json.is_some() && self.protocol != Protocol::RawJson {
            parts.push("JSON".into());
        }
        parts.join(" · ")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SubscriptionUserInfo {
    pub upload: u64,
    pub download: u64,
    pub total: u64,
    pub expire: Option<i64>,
}

impl SubscriptionUserInfo {
    pub fn used(&self) -> u64 {
        self.upload.saturating_add(self.download)
    }

    pub fn fraction(&self) -> Option<f32> {
        if self.total == 0 {
            return None;
        }
        Some((self.used() as f64 / self.total as f64).clamp(0.0, 1.0) as f32)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Subscription {
    pub id: Uuid,
    pub name: String,
    pub url: String,
    pub enabled: bool,
    pub user_agent: String,
    pub send_hwid: bool,
    pub auto_update: bool,
    pub update_interval_hours: u32,
    pub support_url: Option<String>,
    pub user_info: Option<SubscriptionUserInfo>,
    pub last_updated: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
    pub server_count: usize,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum PingMode {
    Tcp,
    UrlTest,
}

impl PingMode {
    pub fn label(self) -> &'static str {
        match self {
            PingMode::Tcp => "TCP",
            PingMode::UrlTest => "HTTP 204",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub theme: ThemeMode,
    pub core: CoreKind,
    pub tunnel_mode: TunnelMode,
    pub socks_port: u16,
    pub http_port: u16,
    pub dns_remote: String,
    pub dns_direct: String,
    pub mtu: u16,
    pub routing_preset: RoutingPreset,
    pub custom_rules: Vec<RoutingRule>,
    /// Сохранённые профили исключений приложений (синхронизируются с excluded_processes)
    #[serde(default)]
    pub app_profiles: Vec<AppProfile>,
    #[serde(default)]
    pub active_app_profile_id: Option<Uuid>,
    /// Имена или полные пути процессов (работает в нативном sing-box TUN)
    pub excluded_processes: Vec<String>,
    pub ping_mode: PingMode,
    pub ping_url: String,
    pub ping_timeout_ms: u64,
    pub ping_concurrency: usize,
    pub auto_sort_by_ping: bool,
    pub close_to_tray: bool,
    pub autostart: bool,
    pub auto_connect: bool,
    #[serde(default = "default_true")]
    pub auto_failover: bool,
    pub hotkey: String,
    pub use_proxy_for_updates: bool,
    pub log_level_min: String,
    pub active_server_id: Option<Uuid>,
    pub tun_interface_name: String,
    pub allow_insecure_default: bool,
}

impl AppSettings {
    /// Гарантирует наличие хотя бы одного профиля исключений приложений и переносит
    /// старый плоский список `excluded_processes` в профиль «Основной».
    pub fn ensure_app_profiles(&mut self) {
        if self.app_profiles.is_empty() {
            let id = Uuid::new_v4();
            self.app_profiles.push(AppProfile {
                id,
                name: "Основной".into(),
                processes: self.excluded_processes.clone(),
            });
            self.active_app_profile_id = Some(id);
            return;
        }
        let valid = self
            .active_app_profile_id
            .is_some_and(|id| self.app_profiles.iter().any(|p| p.id == id));
        if !valid {
            self.active_app_profile_id = self.app_profiles.first().map(|p| p.id);
        }
        self.sync_excluded_from_active_profile();
    }

    pub fn sync_excluded_from_active_profile(&mut self) {
        if let Some(id) = self.active_app_profile_id {
            if let Some(p) = self.app_profiles.iter().find(|p| p.id == id) {
                self.excluded_processes = p.processes.clone();
            }
        }
    }

    pub fn active_app_profile(&self) -> Option<&AppProfile> {
        let id = self.active_app_profile_id?;
        self.app_profiles.iter().find(|p| p.id == id)
    }

    pub fn active_app_profile_mut(&mut self) -> Option<&mut AppProfile> {
        let id = self.active_app_profile_id?;
        self.app_profiles.iter_mut().find(|p| p.id == id)
    }

    pub fn select_app_profile(&mut self, id: Uuid) {
        if self.app_profiles.iter().any(|p| p.id == id) {
            self.active_app_profile_id = Some(id);
            self.sync_excluded_from_active_profile();
        }
    }

    pub fn create_app_profile(&mut self, name: String) -> Uuid {
        let id = Uuid::new_v4();
        self.app_profiles.push(AppProfile {
            id,
            name,
            processes: Vec::new(),
        });
        self.active_app_profile_id = Some(id);
        self.sync_excluded_from_active_profile();
        id
    }

    pub fn delete_app_profile(&mut self, id: Uuid) -> bool {
        if self.app_profiles.len() <= 1 {
            return false;
        }
        let before = self.app_profiles.len();
        self.app_profiles.retain(|p| p.id != id);
        if self.app_profiles.len() == before {
            return false;
        }
        if self.active_app_profile_id == Some(id) {
            self.active_app_profile_id = self.app_profiles.first().map(|p| p.id);
        }
        self.sync_excluded_from_active_profile();
        true
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            core: CoreKind::SingBox,
            tunnel_mode: TunnelMode::TunNative,
            socks_port: 10808,
            http_port: 10809,
            dns_remote: "https://1.1.1.1/dns-query".into(),
            dns_direct: "77.88.8.8".into(),
            mtu: 1400,
            routing_preset: RoutingPreset::BypassRuLan,
            custom_rules: Vec::new(),
            app_profiles: Vec::new(),
            active_app_profile_id: None,
            excluded_processes: Vec::new(),
            ping_mode: PingMode::UrlTest,
            ping_url: "https://www.gstatic.com/generate_204".into(),
            ping_timeout_ms: 4000,
            ping_concurrency: 12,
            auto_sort_by_ping: true,
            close_to_tray: true,
            autostart: false,
            auto_connect: false,
            auto_failover: true,
            hotkey: "Ctrl+Shift+V".into(),
            use_proxy_for_updates: false,
            log_level_min: "Trace".into(),
            active_server_id: None,
            tun_interface_name: if cfg!(target_os = "macos") {
                "utun233".into()
            } else if cfg!(target_os = "linux") {
                "flowerytun0".into()
            } else {
                "FloweryTUN".into()
            },
            allow_insecure_default: false,
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AppStateData {
    pub settings: AppSettings,
    pub subscriptions: Vec<Subscription>,
    pub servers: Vec<ServerProfile>,
    pub installed_versions: InstalledVersions,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct InstalledVersions {
    pub xray: Option<String>,
    pub sing_box: Option<String>,
    pub tun2proxy: Option<String>,
    pub geo_updated: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionPhase {
    Disconnected,
    CheckingBinaries,
    GeneratingConfig,
    StartingCore,
    StartingTun,
    ApplyingProxy,
    VerifyingConnection,
    Connected,
    Stopping,
    Failed(String),
}

impl ConnectionPhase {
    pub fn label(&self) -> String {
        match self {
            ConnectionPhase::Disconnected => "Отключено".into(),
            ConnectionPhase::CheckingBinaries => "Проверка ядер…".into(),
            ConnectionPhase::GeneratingConfig => "Генерация конфига…".into(),
            ConnectionPhase::StartingCore => "Запуск ядра…".into(),
            ConnectionPhase::StartingTun => "Поднятие TUN-адаптера…".into(),
            ConnectionPhase::ApplyingProxy => "Применение системного прокси…".into(),
            ConnectionPhase::VerifyingConnection => "Проверка связи…".into(),
            ConnectionPhase::Connected => "Подключено".into(),
            ConnectionPhase::Stopping => "Остановка…".into(),
            ConnectionPhase::Failed(msg) => format!("Ошибка: {msg}"),
        }
    }

    pub fn is_busy(&self) -> bool {
        matches!(
            self,
            ConnectionPhase::CheckingBinaries
                | ConnectionPhase::GeneratingConfig
                | ConnectionPhase::StartingCore
                | ConnectionPhase::StartingTun
                | ConnectionPhase::ApplyingProxy
                | ConnectionPhase::VerifyingConnection
                | ConnectionPhase::Stopping
        )
    }

    pub fn is_connected(&self) -> bool {
        matches!(self, ConnectionPhase::Connected)
    }
}

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub root: PathBuf,
    pub bin_dir: PathBuf,
    pub run_dir: PathBuf,
    pub log_dir: PathBuf,
    pub state_file: PathBuf,
    pub sysproxy_backup: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Self {
        let root = if cfg!(windows) {
            std::env::var_os("APPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
                .join("FloweryXray")
        } else if cfg!(target_os = "macos") {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
                .join("Library/Application Support/FloweryXray")
        } else {
            std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
                .unwrap_or_else(|| PathBuf::from("."))
                .join("flowery-xray")
        };
        let paths = Self {
            bin_dir: root.join("bin"),
            run_dir: root.join("run"),
            log_dir: root.join("logs"),
            state_file: root.join("state.json"),
            sysproxy_backup: root.join("sysproxy_backup.json"),
            root,
        };
        let _ = std::fs::create_dir_all(&paths.bin_dir);
        let _ = std::fs::create_dir_all(&paths.run_dir);
        let _ = std::fs::create_dir_all(&paths.log_dir);
        paths
    }

    pub fn xray_exe(&self) -> PathBuf {
        self.bin_dir.join(if cfg!(windows) { "xray.exe" } else { "xray" })
    }

    pub fn singbox_exe(&self) -> PathBuf {
        self.bin_dir.join(if cfg!(windows) { "sing-box.exe" } else { "sing-box" })
    }

    pub fn tun2proxy_exe(&self) -> PathBuf {
        self.bin_dir
            .join(if cfg!(windows) { "tun2proxy-bin.exe" } else { "tun2proxy-bin" })
    }

    pub fn wintun_dll(&self) -> PathBuf {
        self.bin_dir.join("wintun.dll")
    }

    pub fn geoip_dat(&self) -> PathBuf {
        self.bin_dir.join("geoip.dat")
    }

    pub fn geosite_dat(&self) -> PathBuf {
        self.bin_dir.join("geosite.dat")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ComponentKind {
    Xray,
    SingBox,
    Tun2Proxy,
    GeoData,
}

impl ComponentKind {
    pub fn label(self) -> &'static str {
        match self {
            ComponentKind::Xray => "Xray-core",
            ComponentKind::SingBox => "sing-box",
            ComponentKind::Tun2Proxy => "tun2proxy + wintun",
            ComponentKind::GeoData => "GeoIP / GeoSite",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_server() -> ServerProfile {
        ServerProfile {
            id: Uuid::new_v4(),
            subscription_id: None,
            name: "🇩🇪 Germany Test".into(),
            custom_name: None,
            favorite: false,
            protocol: Protocol::Vless,
            address: "example.com".into(),
            port: 443,
            raw_uri: None,
            raw_json: None,
            transport: "tcp".into(),
            security: "tls".into(),
            uuid_or_pass: Some("00000000-0000-0000-0000-000000000000".into()),
            sni: Some("example.com".into()),
            host: None,
            path: None,
            fingerprint: Some("chrome".into()),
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
    fn display_title_prefers_non_blank_custom_name() {
        let mut s = sample_server();
        assert_eq!(s.display_title(), "🇩🇪 Germany Test");
        s.custom_name = Some("   ".into());
        assert_eq!(s.display_title(), "🇩🇪 Germany Test");
        s.custom_name = Some("Мой Германия".into());
        assert_eq!(s.display_title(), "Мой Германия");
    }

    #[test]
    fn old_state_json_deserializes_with_defaults() {
        let mut settings = serde_json::to_value(AppSettings::default()).unwrap();
        settings
            .as_object_mut()
            .unwrap()
            .insert("quick_packs".into(), serde_json::json!(["YouTube"]));
        let _decoded: AppSettings = serde_json::from_value(settings).expect("compat settings");

        let mut srv = serde_json::to_value(sample_server()).unwrap();
        srv.as_object_mut().unwrap().remove("custom_name");
        srv.as_object_mut().unwrap().remove("favorite");
        let decoded_srv: ServerProfile = serde_json::from_value(srv).expect("compat server");
        assert_eq!(decoded_srv.custom_name, None);
        assert!(!decoded_srv.favorite);
    }

    #[test]
    fn app_profiles_migrate_switch_and_delete() {
        let mut s = AppSettings::default();
        s.excluded_processes = vec!["steam.exe".into(), "discord.exe".into()];
        s.ensure_app_profiles();
        assert_eq!(s.app_profiles.len(), 1);
        assert_eq!(s.active_app_profile().unwrap().name, "Основной");
        assert_eq!(s.excluded_processes.len(), 2);

        let main_id = s.active_app_profile_id.unwrap();
        let games_id = s.create_app_profile("Игры".into());
        assert!(s.excluded_processes.is_empty());
        s.active_app_profile_mut().unwrap().processes.push("cs2.exe".into());
        s.sync_excluded_from_active_profile();
        assert_eq!(s.excluded_processes, vec!["cs2.exe".to_string()]);

        s.select_app_profile(main_id);
        assert_eq!(s.excluded_processes, vec!["steam.exe".to_string(), "discord.exe".to_string()]);

        assert!(s.delete_app_profile(games_id));
        assert!(!s.delete_app_profile(main_id));
    }

    #[test]
    fn subtitle_does_not_duplicate_json_label() {
        let mut s = sample_server();
        s.protocol = Protocol::RawJson;
        s.raw_json = Some(serde_json::json!({}));
        let sub = s.subtitle();
        assert_eq!(sub.matches("JSON").count(), 1, "subtitle was: {sub}");
    }

    #[cfg(windows)]
    #[test]
    fn win32_proc_list_and_netstats_smoke() {
        let procs = crate::platform::proc_list::list_running_processes();
        assert!(!procs.is_empty());
        assert!(!procs.iter().any(|p| p.eq_ignore_ascii_case("svchost.exe")));
        let _ = crate::platform::netstats::read_tun_counters("nonexistent-flowery-test-if");
    }
}
