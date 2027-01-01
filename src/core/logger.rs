use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};

use super::error_translator::{translate_error, ErrorHint};

const MAX_MEMORY_ENTRIES: usize = 5000;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

impl LogLevel {
    pub fn short(self) -> &'static str {
        match self {
            LogLevel::Trace => "TRC",
            LogLevel::Debug => "DBG",
            LogLevel::Info => "INF",
            LogLevel::Warn => "WRN",
            LogLevel::Error => "ERR",
        }
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            LogLevel::Trace => "Трассировка",
            LogLevel::Debug => "Отладка",
            LogLevel::Info => "Инфо",
            LogLevel::Warn => "Внимание",
            LogLevel::Error => "Ошибка",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum LogCategory {
    Ui,
    App,
    Config,
    Sub,
    Core,
    Tun,
    Proxy,
    Ping,
    Routing,
    Updater,
    Windows,
}

impl LogCategory {
    pub fn tag(self) -> &'static str {
        match self {
            LogCategory::Ui => "UI",
            LogCategory::App => "APP",
            LogCategory::Config => "CFG",
            LogCategory::Sub => "SUB",
            LogCategory::Core => "CORE",
            LogCategory::Tun => "TUN",
            LogCategory::Proxy => "PROXY",
            LogCategory::Ping => "PING",
            LogCategory::Routing => "ROUTE",
            LogCategory::Updater => "UPD",
            LogCategory::Windows => "WIN",
        }
    }

    pub fn all() -> &'static [LogCategory] {
        &[
            LogCategory::Ui,
            LogCategory::App,
            LogCategory::Config,
            LogCategory::Sub,
            LogCategory::Core,
            LogCategory::Tun,
            LogCategory::Proxy,
            LogCategory::Ping,
            LogCategory::Routing,
            LogCategory::Updater,
            LogCategory::Windows,
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub id: u64,
    pub timestamp: DateTime<Local>,
    pub level: LogLevel,
    pub category: LogCategory,
    /// Короткое название действия ("Старт ядра", "Клик: Подключить", "Запрос подписки")
    pub action: String,
    /// Понятное описание на русском
    pub message: String,
    /// Технические детали (сырой вывод stderr, JSON-путь, HTTP-заголовки без секретов)
    pub detail: Option<String>,
    /// Автоматически расшифрованная подсказка по ошибке
    pub hint: Option<ErrorHint>,
}

struct LoggerInner {
    next_id: u64,
    version: u64,
    entries: VecDeque<LogEntry>,
    log_dir: PathBuf,
    write_to_file: bool,
    last_error: Option<LogEntry>,
}

#[derive(Clone)]
pub struct AppLogger {
    inner: Arc<Mutex<LoggerInner>>,
}

impl AppLogger {
    pub fn new(log_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&log_dir);
        let logger = Self {
            inner: Arc::new(Mutex::new(LoggerInner {
                next_id: 1,
                version: 0,
                entries: VecDeque::with_capacity(512),
                log_dir,
                write_to_file: true,
                last_error: None,
            })),
        };
        logger.log(
            LogLevel::Info,
            LogCategory::App,
            "Инициализация логгера",
            "Журнал действий и ошибок запущен",
            Some(format!("Каталог логов: {}", logger.log_dir().display())),
        );
        logger
    }

    pub fn log_dir(&self) -> PathBuf {
        self.inner.lock().unwrap().log_dir.clone()
    }

    pub fn version(&self) -> u64 {
        self.inner.lock().unwrap().version
    }

    pub fn last_error(&self) -> Option<LogEntry> {
        self.inner.lock().unwrap().last_error.clone()
    }

    pub fn clear_last_error(&self) {
        let mut g = self.inner.lock().unwrap();
        g.last_error = None;
        g.version += 1;
    }

    pub fn log(
        &self,
        level: LogLevel,
        category: LogCategory,
        action: impl Into<String>,
        message: impl Into<String>,
        detail: Option<String>,
    ) -> LogEntry {
        let action = action.into();
        let message = message.into();

        // Автоматическая расшифровка ошибок на русском
        let hint = if matches!(level, LogLevel::Warn | LogLevel::Error) {
            let combined = match &detail {
                Some(d) => format!("{message}\n{d}"),
                None => message.clone(),
            };
            translate_error(&combined)
        } else {
            None
        };

        let mut g = self.inner.lock().unwrap();
        let id = g.next_id;
        g.next_id += 1;
        let entry = LogEntry {
            id,
            timestamp: Local::now(),
            level,
            category,
            action,
            message,
            detail,
            hint,
        };

        if entry.level == LogLevel::Error {
            g.last_error = Some(entry.clone());
        }

        if g.write_to_file {
            append_to_file(&g.log_dir, &entry);
        }

        if g.entries.len() >= MAX_MEMORY_ENTRIES {
            g.entries.pop_front();
        }
        g.entries.push_back(entry.clone());
        g.version += 1;
        entry
    }

    pub fn trace(&self, cat: LogCategory, action: impl Into<String>, msg: impl Into<String>) {
        self.log(LogLevel::Trace, cat, action, msg, None);
    }

    pub fn debug(
        &self,
        cat: LogCategory,
        action: impl Into<String>,
        msg: impl Into<String>,
        detail: Option<String>,
    ) {
        self.log(LogLevel::Debug, cat, action, msg, detail);
    }

    pub fn info(
        &self,
        cat: LogCategory,
        action: impl Into<String>,
        msg: impl Into<String>,
        detail: Option<String>,
    ) {
        self.log(LogLevel::Info, cat, action, msg, detail);
    }

    pub fn warn(
        &self,
        cat: LogCategory,
        action: impl Into<String>,
        msg: impl Into<String>,
        detail: Option<String>,
    ) {
        self.log(LogLevel::Warn, cat, action, msg, detail);
    }

    pub fn error(
        &self,
        cat: LogCategory,
        action: impl Into<String>,
        msg: impl Into<String>,
        detail: Option<String>,
    ) -> LogEntry {
        self.log(LogLevel::Error, cat, action, msg, detail)
    }

    /// Копирует сырую строку stdout/stderr от ядра с автоматическим определением уровня
    /// и защитой от спама одинаковыми строками подряд (например, 500x "Too many sessions").
    pub fn core_line(&self, core_name: &str, stream: &str, line: &str) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return;
        }
        let low = trimmed.to_lowercase();
        // Штатное сообщение Wintun при создании нового адаптера — не ошибка
        let is_harmless_wintun = low.contains("failed to find matching adapter name")
            || low.contains("using existing driver")
            || low.contains("creating adapter");
        // Штатный сброс открытых сокетов ipstack при остановке tun2proxy — не ошибка
        let is_harmless_ipstack_close =
            low.contains("failed to send session removal") && low.contains("channel closed");
        // Штатное сообщение запуска Xray (в stdout приходит с тегом [Warning])
        let is_xray_started =
            low.contains("[warning] core: xray") && low.contains("started");
        let level = if is_harmless_wintun || is_harmless_ipstack_close {
            LogLevel::Debug
        } else if is_xray_started {
            LogLevel::Info
        } else if stream == "stderr"
            && (low.contains("error")
                || low.contains("fatal")
                || low.contains("panic")
                || low.contains("failed"))
            || low.contains("[error]")
            || low.contains("fatal")
            || low.contains("panic:")
        {
            LogLevel::Error
        } else if low.contains("[warning]") || low.contains("warn") {
            LogLevel::Warn
        } else if low.contains("[debug]") || low.contains("debug ") {
            LogLevel::Debug
        } else if low.contains("[info]") || low.contains("info ") {
            LogLevel::Info
        } else {
            LogLevel::Trace
        };

        let cat = if core_name.to_lowercase().contains("tun2proxy") {
            LogCategory::Tun
        } else {
            LogCategory::Core
        };

        let summary = if level >= LogLevel::Warn {
            if let Some(hint) = translate_error(trimmed) {
                hint.title
            } else {
                trimmed.chars().take(180).collect()
            }
        } else {
            trimmed.chars().take(180).collect()
        };

        // Подавляем подряд идущие дубли одной и той же строки (не даёт раздуть лог до 20 МБ)
        {
            let g = self.inner.lock().unwrap();
            if let Some(last) = g.entries.back() {
                if last.detail.as_deref() == Some(trimmed) {
                    return;
                }
            }
        }

        self.log(
            level,
            cat,
            format!("{core_name} ({stream})"),
            summary,
            Some(trimmed.to_string()),
        );
    }

    pub fn snapshot(&self) -> Vec<LogEntry> {
        self.inner.lock().unwrap().entries.iter().cloned().collect()
    }

    pub fn clear(&self) {
        let mut g = self.inner.lock().unwrap();
        g.entries.clear();
        g.last_error = None;
        g.version += 1;
        drop(g);
        self.info(LogCategory::Ui, "Очистка журнала", "Лог в окне очищен (файл сохранён)", None);
    }

    /// Формирует аккуратный диагностический отчёт с маскировкой чувствительных значений
    pub fn build_report(&self, header_meta: &str) -> String {
        let entries = self.snapshot();
        let mut out = String::new();
        out.push_str("=== FloweryXray Diagnostic Report ===\n");
        out.push_str(header_meta);
        out.push_str("\n\n--- Расшифрованные ошибки ---\n");
        let mut err_count = 0usize;
        for e in entries.iter().rev() {
            if let Some(h) = &e.hint {
                out.push_str(&format!(
                    "[{}] [{}] {} ({})\n  Причина: {}\n  Действие: {}\n",
                    e.timestamp.format("%H:%M:%S%.3f"),
                    e.category.tag(),
                    h.title,
                    h.code,
                    h.cause,
                    h.action
                ));
                err_count += 1;
                if err_count >= 12 {
                    break;
                }
            }
        }
        if err_count == 0 {
            out.push_str("Расшифрованных ошибок не зафиксировано.\n");
        }

        out.push_str("\n--- Последние 120 записей журнала ---\n");
        let skip = entries.len().saturating_sub(120);
        for e in entries.iter().skip(skip) {
            out.push_str(&format!(
                "[{}] [{}] [{}] {}: {}\n",
                e.timestamp.format("%H:%M:%S%.3f"),
                e.level.short(),
                e.category.tag(),
                e.action,
                redact_secrets(&e.message)
            ));
            if let Some(d) = &e.detail {
                out.push_str(&format!("    > {}\n", redact_secrets(d)));
            }
        }
        out
    }

    pub fn current_log_file(&self) -> PathBuf {
        let dir = self.log_dir();
        let name = format!("flowery-{}.log", Local::now().format("%Y-%m-%d"));
        dir.join(name)
    }
}

fn append_to_file(dir: &PathBuf, entry: &LogEntry) {
    let name = format!("flowery-{}.log", entry.timestamp.format("%Y-%m-%d"));
    let path = dir.join(name);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(
            f,
            "[{}] [{}] [{}] {}: {}",
            entry.timestamp.format("%Y-%m-%d %H:%M:%S%.3f"),
            entry.level.short(),
            entry.category.tag(),
            entry.action,
            redact_secrets(&entry.message)
        );
        if let Some(d) = &entry.detail {
            let _ = writeln!(f, "    detail: {}", redact_secrets(d));
        }
        if let Some(h) = &entry.hint {
            let _ = writeln!(f, "    hint[{}]: {} | {}", h.code, h.title, h.action);
        }
    }
}

/// Маскирует UUID, пароли, токены, privateKey, shortId, auth в отчётах и файлах логов
pub fn redact_secrets(input: &str) -> String {
    let mut s = input.to_string();
    // UUID
    if let Ok(re) = regex::Regex::new(r"[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}") {
        s = re.replace_all(&s, "<uuid>").to_string();
    }
    // password / pbk / sid / auth
    if let Ok(re) = regex::Regex::new(r#"(?i)(password|pbk|publickey|privatekey|token|secret|auth|sid|shortid)\s*([=:])\s*"?[^"\s&,;]+"?"#) {
        s = re.replace_all(&s, "$1$2<redacted>").to_string();
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_line_downgrades_harmless_ipstack_close_and_xray_started() {
        let logger = AppLogger {
            inner: Arc::new(Mutex::new(LoggerInner {
                next_id: 1,
                version: 0,
                entries: VecDeque::new(),
                log_dir: PathBuf::new(),
                write_to_file: false,
                last_error: None,
            })),
        };
        logger.core_line(
            "tun2proxy",
            "stderr",
            "[2026-12-29T09:12:13Z ERROR ipstack] Failed to send session removal for TCP 10.0.0.33:57277 -> 185.86.145.45:61443: channel closed",
        );
        logger.core_line(
            "Xray",
            "stdout",
            "2026/12/29 20:30:09.601414 [Warning] core: Xray 26.11.9 started",
        );

        let snap = logger.snapshot();
        let ipstack_entry = snap
            .iter()
            .find(|e| e.action == "tun2proxy (stderr)")
            .expect("ipstack entry missing");
        assert_eq!(ipstack_entry.level, LogLevel::Debug);
        assert!(logger.last_error().is_none());

        let xray_entry = snap
            .iter()
            .find(|e| e.action == "Xray (stdout)")
            .expect("xray started entry missing");
        assert_eq!(xray_entry.level, LogLevel::Info);
    }
}
