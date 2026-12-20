use std::error::Error;
use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Utc;
use futures_util::StreamExt;
use tokio::sync::mpsc;

use crate::core::logger::{AppLogger, LogCategory};
use crate::core::models::{AppPaths, ComponentKind, InstalledVersions};

#[derive(Debug, Clone)]
pub struct UpdateProgress {
    pub component: ComponentKind,
    pub status: String,
    pub downloaded: u64,
    pub total: Option<u64>,
    pub done: bool,
    pub error: Option<String>,
    pub installed_version: Option<String>,
}

fn repo_for(kind: ComponentKind) -> (&'static str, &'static str) {
    match kind {
        ComponentKind::Xray => ("XTLS", "Xray-core"),
        ComponentKind::SingBox => ("SagerNet", "sing-box"),
        ComponentKind::Tun2Proxy => ("tun2proxy", "tun2proxy"),
        ComponentKind::GeoData => ("Loyalsoldier", "v2ray-rules-dat"),
    }
}

fn format_error_chain(err: &(dyn Error + 'static)) -> String {
    let mut parts = vec![err.to_string()];
    let mut src = err.source();
    while let Some(s) = src {
        parts.push(s.to_string());
        src = s.source();
    }
    parts.join(" → ")
}

fn build_client(proxy_url: Option<&str>, follow_redirects: bool) -> Result<reqwest::Client, String> {
    let policy = if follow_redirects {
        reqwest::redirect::Policy::limited(10)
    } else {
        reqwest::redirect::Policy::none()
    };
    let mut b = reqwest::Client::builder()
        .user_agent("FloweryXray/0.1.0")
        .redirect(policy)
        .timeout(Duration::from_secs(180));
    if let Some(p) = proxy_url {
        if let Ok(pr) = reqwest::Proxy::all(p) {
            b = b.proxy(pr);
        }
    }
    b.build().map_err(|e| format!("HTTP client error: {e}"))
}

/// Узнаёт последний тег напрямую через 302-редирект github.com/{owner}/{repo}/releases/latest,
/// обходя заблокированный/отравленный api.github.com и лимиты GitHub API (403).
async fn resolve_latest_tag(owner: &str, repo: &str, proxy_url: Option<&str>) -> Result<String, String> {
    let client = build_client(proxy_url, false)?;
    let url = format!("https://github.com/{owner}/{repo}/releases/latest");
    let resp = client
        .get(&url)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("Ошибка соединения с {url}: {}", format_error_chain(&e)))?;

    if let Some(loc) = resp.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()) {
        if let Some((_, tag)) = loc.rsplit_once("/tag/") {
            let clean = tag.trim().trim_end_matches('/');
            if !clean.is_empty() {
                return Ok(clean.to_string());
            }
        }
        return Err(format!("Неожиданный Location от GitHub: {loc}"));
    }

    Err(format!(
        "GitHub не вернул редирект на последний релиз (HTTP {}) для {owner}/{repo}",
        resp.status()
    ))
}

fn direct_asset_urls(kind: ComponentKind, tag: &str) -> Vec<(String, String)> {
    let (owner, repo) = repo_for(kind);
    let base = format!("https://github.com/{owner}/{repo}/releases/download/{tag}");
    let is_arm64 = cfg!(target_arch = "aarch64");
    match kind {
        ComponentKind::Xray => {
            let fname = if cfg!(windows) {
                if is_arm64 { "Xray-windows-arm64-v8a.zip" } else { "Xray-windows-64.zip" }
            } else if cfg!(target_os = "macos") {
                if is_arm64 { "Xray-macos-arm64-v8a.zip" } else { "Xray-macos-64.zip" }
            } else if is_arm64 {
                "Xray-linux-arm64-v8a.zip"
            } else {
                "Xray-linux-64.zip"
            };
            vec![(fname.into(), format!("{base}/{fname}"))]
        }
        ComponentKind::SingBox => {
            let ver = tag.strip_prefix('v').unwrap_or(tag);
            let arch = if is_arm64 { "arm64" } else { "amd64" };
            let fname = if cfg!(windows) {
                format!("sing-box-{ver}-windows-{arch}.zip")
            } else if cfg!(target_os = "macos") {
                format!("sing-box-{ver}-darwin-{arch}.tar.gz")
            } else {
                format!("sing-box-{ver}-linux-{arch}.tar.gz")
            };
            vec![(fname.clone(), format!("{base}/{fname}"))]
        }
        ComponentKind::Tun2Proxy => {
            let fname = if cfg!(windows) {
                if is_arm64 {
                    "tun2proxy-aarch64-pc-windows-msvc.zip"
                } else {
                    "tun2proxy-x86_64-pc-windows-msvc.zip"
                }
            } else if cfg!(target_os = "macos") {
                if is_arm64 {
                    "tun2proxy-aarch64-apple-darwin.zip"
                } else {
                    "tun2proxy-x86_64-apple-darwin.zip"
                }
            } else if is_arm64 {
                "tun2proxy-aarch64-unknown-linux-gnu.zip"
            } else {
                "tun2proxy-x86_64-unknown-linux-gnu.zip"
            };
            vec![(fname.into(), format!("{base}/{fname}"))]
        }
        ComponentKind::GeoData => vec![
            ("geoip.dat".into(), format!("{base}/geoip.dat")),
            ("geosite.dat".into(), format!("{base}/geosite.dat")),
        ],
    }
}

pub fn detect_installed_versions(paths: &AppPaths) -> InstalledVersions {
    InstalledVersions {
        xray: paths.xray_exe().exists().then(|| read_exe_version(&paths.xray_exe(), &["version"])).flatten(),
        sing_box: paths.singbox_exe().exists().then(|| read_exe_version(&paths.singbox_exe(), &["version"])).flatten(),
        tun2proxy: paths.tun2proxy_exe().exists().then(|| read_exe_version(&paths.tun2proxy_exe(), &["--version"])).flatten(),
        geo_updated: paths
            .geoip_dat()
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .map(|t| t.into()),
    }
}

fn read_exe_version(exe: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = std::process::Command::new(exe);
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let first = text.lines().next()?.trim();
    if first.is_empty() {
        None
    } else {
        Some(first.chars().take(48).collect())
    }
}

pub fn has_required_binaries(paths: &AppPaths) -> (bool, bool, bool, bool) {
    let tun2_ok = if cfg!(windows) {
        paths.tun2proxy_exe().exists() && paths.wintun_dll().exists()
    } else {
        paths.tun2proxy_exe().exists()
    };
    (
        paths.xray_exe().exists(),
        paths.singbox_exe().exists(),
        tun2_ok,
        paths.geoip_dat().exists() && paths.geosite_dat().exists(),
    )
}

pub async fn download_component(
    kind: ComponentKind,
    paths: AppPaths,
    proxy_url: Option<String>,
    tx: mpsc::UnboundedSender<UpdateProgress>,
    logger: AppLogger,
) -> Result<String, String> {
    let send = |status: &str, downloaded: u64, total: Option<u64>, done: bool, error: Option<String>, ver: Option<String>| {
        let _ = tx.send(UpdateProgress {
            component: kind,
            status: status.to_string(),
            downloaded,
            total,
            done,
            error,
            installed_version: ver,
        });
    };

    let (owner, repo) = repo_for(kind);
    logger.info(
        LogCategory::Updater,
        "Проверка релиза GitHub",
        format!("Запрос последнего релиза {owner}/{repo} через github.com"),
        Some(format!("Прокси: {}", proxy_url.as_deref().unwrap_or("напрямую"))),
    );
    send("Проверка последней версии на github.com…", 0, None, false, None, None);

    let tag = resolve_latest_tag(owner, repo, proxy_url.as_deref())
        .await
        .map_err(|msg| {
            logger.error(LogCategory::Updater, "GitHub релиз", &msg, Some(msg.clone()));
            send(&msg, 0, None, true, Some(msg.clone()), None);
            msg
        })?;

    logger.info(
        LogCategory::Updater,
        "Найден релиз",
        format!("{}: {tag}", kind.label()),
        None,
    );

    let client = build_client(proxy_url.as_deref(), true)?;
    let assets = direct_asset_urls(kind, &tag);

    if kind == ComponentKind::GeoData {
        for (fname, url) in assets {
            logger.info(
                LogCategory::Updater,
                "Скачивание гео-базы",
                format!("{fname} ({tag})"),
                Some(url.clone()),
            );
            send(&format!("Скачивание {fname}…"), 0, None, false, None, None);
            let bytes = download_bytes(&client, &url, |dl, total| {
                send(&format!("Скачивание {fname}…"), dl, Some(total), false, None, None);
            })
            .await
            .map_err(|e| {
                logger.error(LogCategory::Updater, "Ошибка загрузки гео-базы", &e, Some(url.clone()));
                send(&e, 0, None, true, Some(e.clone()), None);
                e
            })?;
            let target = paths.bin_dir.join(&fname);
            let tmp = paths.bin_dir.join(format!("{fname}.tmp"));
            fs::write(&tmp, &bytes).map_err(|e| format!("Ошибка записи {fname}: {e}"))?;
            let _ = fs::rename(&tmp, &target).or_else(|_| {
                fs::copy(&tmp, &target).map(|_| ()).map(|_| {
                    let _ = fs::remove_file(&tmp);
                })
            });
            logger.info(
                LogCategory::Updater,
                "Гео-база обновлена",
                format!("{fname} ({:.1} МБ)", bytes.len() as f64 / 1048576.0),
                Some(format!("Дата: {}", Utc::now().format("%Y-%m-%d %H:%M"))),
            );
        }
        send(&format!("Обновлено ({tag})"), 0, None, true, None, Some(tag.clone()));
        return Ok(tag);
    }

    let (asset_name, download_url) = assets.into_iter().next().ok_or_else(|| {
        let msg = format!("Не задан архив для {}", kind.label());
        send(&msg, 0, None, true, Some(msg.clone()), None);
        msg
    })?;

    logger.info(
        LogCategory::Updater,
        "Скачивание архива",
        format!("{asset_name} ({tag})"),
        Some(download_url.clone()),
    );
    send(&format!("Скачивание {asset_name}…"), 0, None, false, None, None);

    let data = download_bytes(&client, &download_url, |dl, total| {
        send(&format!("Скачивание {asset_name}…"), dl, Some(total), false, None, None);
    })
    .await
    .map_err(|e| {
        logger.error(LogCategory::Updater, "Ошибка загрузки", &e, Some(download_url.clone()));
        send(&e, 0, None, true, Some(e.clone()), None);
        e
    })?;

    send("Распаковка…", data.len() as u64, Some(data.len() as u64), false, None, None);
    logger.info(
        LogCategory::Updater,
        "Распаковка",
        format!("Извлекаем {asset_name} в {}", paths.bin_dir.display()),
        None,
    );

    let extract_res = if asset_name.ends_with(".tar.gz") {
        extract_component_targz(kind, &data, &paths.bin_dir)
    } else {
        extract_component_zip(kind, &data, &paths.bin_dir)
    };
    extract_res.map_err(|e| {
        logger.error(LogCategory::Updater, "Ошибка распаковки", &e, None);
        send(&e, 0, None, true, Some(e.clone()), None);
        e
    })?;

    logger.info(
        LogCategory::Updater,
        "Компонент установлен",
        format!("{} обновлён до {tag}", kind.label()),
        Some(paths.bin_dir.display().to_string()),
    );
    send(
        &format!("Установлено: {tag}"),
        data.len() as u64,
        Some(data.len() as u64),
        true,
        None,
        Some(tag.clone()),
    );
    Ok(tag)
}

async fn download_bytes<F>(
    client: &reqwest::Client,
    url: &str,
    mut on_progress: F,
) -> Result<Vec<u8>, String>
where
    F: FnMut(u64, u64),
{
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Ошибка скачивания: {}", format_error_chain(&e)))?;
    if !resp.status().is_success() {
        return Err(format!("Сервер загрузки вернул HTTP status {}", resp.status()));
    }
    let total = resp.content_length().unwrap_or(0);
    let mut stream = resp.bytes_stream();
    let mut out = Vec::with_capacity(total.min(64 * 1024 * 1024) as usize);
    let mut downloaded = 0u64;
    let mut last_reported = 0u64;

    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| format!("Обрыв загрузки: {}", format_error_chain(&e)))?;
        out.extend_from_slice(&bytes);
        downloaded += bytes.len() as u64;
        if downloaded - last_reported >= 256 * 1024 || (total > 0 && downloaded >= total) {
            on_progress(downloaded, total);
            last_reported = downloaded;
        }
    }
    Ok(out)
}

fn extract_component_zip(kind: ComponentKind, zip_bytes: &[u8], bin_dir: &Path) -> Result<(), String> {
    let _ = fs::create_dir_all(bin_dir);
    let cursor = Cursor::new(zip_bytes);
    let mut archive = zip::ZipArchive::new(cursor).map_err(|e| format!("Повреждённый ZIP-архив: {e}"))?;

    let wanted: &[&str] = match kind {
        ComponentKind::Xray => &["xray.exe", "xray", "geoip.dat", "geosite.dat", "wintun.dll"],
        ComponentKind::SingBox => &["sing-box.exe", "sing-box"],
        ComponentKind::Tun2Proxy => &["tun2proxy-bin.exe", "tun2proxy-bin", "wintun.dll"],
        ComponentKind::GeoData => &["geoip.dat", "geosite.dat"],
    };

    let mut extracted = 0usize;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| format!("Ошибка чтения записи ZIP: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        let file_name = PathBuf::from(entry.name())
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        if !wanted.iter().any(|w| w.eq_ignore_ascii_case(&file_name)) {
            continue;
        }
        let dest = bin_dir.join(&file_name);
        let tmp = bin_dir.join(format!("{file_name}.tmp"));
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).map_err(|e| format!("Ошибка чтения {file_name}: {e}"))?;
        let mut f = File::create(&tmp).map_err(|e| format!("Не удалось создать {}: {e}", tmp.display()))?;
        f.write_all(&buf).map_err(|e| format!("Ошибка записи {}: {e}", tmp.display()))?;
        drop(f);
        if dest.exists() {
            let _ = fs::remove_file(&dest);
        }
        fs::rename(&tmp, &dest).map_err(|e| {
            format!("Не удалось заменить {} (возможно, ядро запущено): {e}", dest.display())
        })?;
        mark_executable(&dest);
        extracted += 1;
    }

    if extracted == 0 {
        return Err("В архиве не найдены нужные исполняемые файлы".into());
    }
    Ok(())
}

fn extract_component_targz(kind: ComponentKind, bytes: &[u8], bin_dir: &Path) -> Result<(), String> {
    let _ = fs::create_dir_all(bin_dir);
    let tmp_tar = bin_dir.join("_download.tar.gz");
    let tmp_dir = bin_dir.join("_extract_tmp");
    let _ = fs::remove_dir_all(&tmp_dir);
    fs::create_dir_all(&tmp_dir).map_err(|e| format!("Не удалось создать временную папку: {e}"))?;
    fs::write(&tmp_tar, bytes).map_err(|e| format!("Не удалось сохранить архив: {e}"))?;

    let status = std::process::Command::new("tar")
        .args(["-xzf"])
        .arg(&tmp_tar)
        .arg("-C")
        .arg(&tmp_dir)
        .status()
        .map_err(|e| format!("Не удалось запустить tar: {e}"))?;
    let _ = fs::remove_file(&tmp_tar);
    if !status.success() {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err("Ошибка распаковки tar.gz архива".into());
    }

    let wanted: &[&str] = match kind {
        ComponentKind::SingBox => &["sing-box"],
        ComponentKind::Xray => &["xray", "geoip.dat", "geosite.dat"],
        ComponentKind::Tun2Proxy => &["tun2proxy-bin"],
        ComponentKind::GeoData => &["geoip.dat", "geosite.dat"],
    };

    let mut extracted = 0usize;
    let mut stack = vec![tmp_dir.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let fname = p
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            if wanted.iter().any(|w| w.eq_ignore_ascii_case(&fname)) {
                let dest = bin_dir.join(&fname);
                let _ = fs::remove_file(&dest);
                fs::rename(&p, &dest)
                    .or_else(|_| fs::copy(&p, &dest).map(|_| ()))
                    .map_err(|e| format!("Не удалось установить {fname}: {e}"))?;
                mark_executable(&dest);
                extracted += 1;
            }
        }
    }
    let _ = fs::remove_dir_all(&tmp_dir);
    if extracted == 0 {
        return Err("В tar.gz архиве не найдены нужные файлы".into());
    }
    Ok(())
}

fn mark_executable(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        if !name.ends_with(".dat") && !name.ends_with(".dll") {
            if let Ok(meta) = fs::metadata(path) {
                let mut perms = meta.permissions();
                perms.set_mode(0o755);
                let _ = fs::set_permissions(path, perms);
            }
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}
