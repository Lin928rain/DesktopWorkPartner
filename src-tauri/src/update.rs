use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::{Signature, VerifyingKey};
use reqwest::blocking::Client;
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Cursor, Read},
    path::Path,
    process::Command,
    sync::Mutex,
    time::Duration,
};
use tauri::{AppHandle, Emitter};

const RELEASES: &str = "https://github.com/Lin928rain/DesktopWorkPartner/releases";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const PROGRAMS: [&str; 2] = ["dwp.exe", "workpartner.exe"];
const MAX_ARCHIVE: u64 = 96 * 1024 * 1024;
static INSTALL: Mutex<()> = Mutex::new(());

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;

#[derive(Deserialize)]
struct Envelope {
    payload: String,
    signature: String,
}
#[derive(Deserialize, Serialize)]
struct Release {
    app: String,
    target: String,
    version: String,
    notes: String,
    sha256: String,
    size: u64,
}

fn verify(bytes: &[u8], key: &VerifyingKey) -> Result<Release> {
    let doc: Envelope = serde_json::from_slice(bytes).context("版本清单格式错误")?;
    let sig = Signature::from_slice(&STANDARD.decode(doc.signature)?)?;
    key.verify_strict(doc.payload.as_bytes(), &sig)
        .context("更新签名无效，已停止更新")?;
    let r: Release = serde_json::from_str(&doc.payload)?;
    let v = Version::parse(&r.version)?;
    ensure!(
        v.pre.is_empty()
            && v.build.is_empty()
            && r.app == "app.desktopworkpartner.desktop"
            && r.target == "windows-x86_64"
            && (1..=MAX_ARCHIVE).contains(&r.size),
        "此更新不适用于当前程序"
    );
    Ok(r)
}

fn client() -> Result<Client> {
    Ok(Client::builder()
        .https_only(true)
        .user_agent(concat!("WorkPartner/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(180))
        .build()?)
}
fn explain(error: anyhow::Error) -> String {
    if let Some(http) = error.downcast_ref::<reqwest::Error>() {
        return match http.status().map(|s| s.as_u16()) {
            Some(404) => "暂未找到对应的发布文件，请稍后重新检查。".into(),
            Some(code) => format!("GitHub 暂时无法提供更新（HTTP {code}），请稍后重试。"),
            None if http.is_timeout() => "连接 GitHub 超时，请检查网络后重试。".into(),
            None => "无法从 GitHub 下载更新，请检查网络和代理设置。".into(),
        };
    }
    format!("{error:#}")
}
fn latest(http: &Client) -> Result<Release> {
    let mut data = Vec::new();
    http.get(format!("{RELEASES}/latest/download/latest.json"))
        .timeout(Duration::from_secs(25))
        .send()?
        .error_for_status()?
        .take(65537)
        .read_to_end(&mut data)?;
    ensure!(data.len() <= 65536, "版本清单过大");
    let key = STANDARD.decode(include_str!("../update.pub").trim())?;
    verify(
        &data,
        &VerifyingKey::from_bytes(key.as_slice().try_into()?)?,
    )
}

fn newer(r: &Release, current: &str) -> Result<bool> {
    Ok(Version::parse(&r.version)? > Version::parse(current)?)
}

#[tauri::command]
pub async fn check_update() -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(|| -> Result<_> {
        let r = latest(&client()?)?;
        Ok(
            serde_json::json!({"current":VERSION,"latest":r.version,"available":newer(&r,VERSION)?,
            "notes":r.notes,"size":r.size}),
        )
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(explain)
}

fn download(mut src: impl Read, r: &Release, mut report: impl FnMut(u64)) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    let mut buf = [0; 65536];
    let mut last = 0;
    loop {
        let n = src.read(&mut buf)?;
        if n == 0 {
            break;
        }
        ensure!(
            (data.len() + n) as u64 <= r.size,
            "下载超出签名清单声明的大小"
        );
        data.extend_from_slice(&buf[..n]);
        let pct = data.len() as u64 * 100 / r.size;
        if pct > last {
            report(pct);
            last = pct;
        }
    }
    ensure!(data.len() as u64 == r.size, "下载中断，请重试");
    ensure!(
        format!("{:x}", Sha256::digest(&data)) == r.sha256,
        "更新包校验失败"
    );
    Ok(data)
}

fn unpack(data: &[u8], version: &str, stage: &Path) -> Result<()> {
    let mut archive = zip::ZipArchive::new(Cursor::new(data))?;
    for name in PROGRAMS {
        let mut src = archive.by_name(&format!("WorkPartner-{version}-win-x64/{name}"))?;
        let size = src.size();
        ensure!(
            src.is_file() && (1..=160 * 1024 * 1024).contains(&size),
            "更新文件异常"
        );
        let mut dest = fs::File::create_new(stage.join(name))?;
        ensure!(
            std::io::copy(&mut (&mut src).take(size + 1), &mut dest)? == size,
            "解压文件不完整"
        );
        dest.sync_all()?;
    }
    Ok(())
}

// All paths are on the same volume. Keep the old programs until the new process has started.
fn swap(root: &Path, stage: &Path, start: impl FnOnce() -> Result<()>) -> Result<()> {
    let mut saved = Vec::new();
    let mut installed = Vec::new();
    let result = (|| -> Result<()> {
        for name in PROGRAMS {
            let path = root.join(name);
            ensure!(
                fs::symlink_metadata(&path)?.is_file(),
                "请在完整解压后的程序目录更新"
            );
            fs::rename(&path, stage.join(format!("{name}.old")))
                .context("无法替换程序，请关闭正在使用的命令行并重试")?;
            saved.push(name);
            fs::rename(stage.join(name), &path)?;
            installed.push(name);
        }
        start()
    })();
    if let Err(error) = result {
        let mut failed = false;
        for name in installed.into_iter().rev() {
            if fs::rename(root.join(name), stage.join(name)).is_err() {
                failed = true;
            }
        }
        for name in saved.into_iter().rev() {
            if fs::rename(stage.join(format!("{name}.old")), root.join(name)).is_err() {
                failed = true;
            }
        }
        ensure!(!failed, "未能完整恢复，旧文件保存在 {}", stage.display());
        return Err(error);
    }
    Ok(())
}

fn install(app: &AppHandle, expected: &str) -> Result<()> {
    let _lock = INSTALL
        .try_lock()
        .map_err(|_| anyhow::anyhow!("正在更新"))?;
    let exe = std::env::current_exe()?;
    let root = exe.parent().context("找不到程序目录")?;
    ensure!(
        exe.file_name()
            .is_some_and(|x| x.eq_ignore_ascii_case("workpartner.exe"))
            && root.join("dwp.exe").is_file(),
        "请将 workpartner.exe 和 dwp.exe 保留在同一目录"
    );
    let http = client()?;
    let r = latest(&http)?;
    ensure!(
        r.version == expected && newer(&r, VERSION)?,
        "版本已变化，请重新检查"
    );
    let version = &r.version;
    let stage = tempfile::Builder::new()
        .prefix(".workpartner-update-")
        .tempdir_in(root)
        .context("无法写入安装目录，请将便携版移动到可写目录")?;
    let src = http
        .get(format!(
            "{RELEASES}/download/v{version}/WorkPartner-{version}-win-x64.zip"
        ))
        .send()?
        .error_for_status()?;
    let data = download(src, &r, |p| {
        let _ = app.emit_to("main", "update-progress", p);
    })?;
    unpack(&data, version, stage.path())?;
    let path = stage.keep();
    let result = swap(root, &path, || {
        Command::new(&exe)
            .arg("--after-update")
            .arg(std::process::id().to_string())
            .arg(path.file_name().unwrap())
            .spawn()
            .context("启动新版本失败")?;
        Ok(())
    });
    if result.is_err() {
        for name in PROGRAMS {
            let _ = fs::remove_file(path.join(name));
        }
        let _ = fs::remove_dir(path);
    }
    result
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    window: tauri::WebviewWindow,
    version: String,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err("请从主窗口更新".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        install(&app, &version).map_err(explain)?;
        app.exit(0);
        Ok::<_, String>(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(windows)]
pub fn after_update() {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
    };
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("--after-update") {
        return;
    }
    let Some(pid) = args.next().and_then(|s| s.parse::<u32>().ok()) else {
        return;
    };
    let Some(dir) = args.next() else { return };
    if !dir
        .strip_prefix(".workpartner-update-")
        .is_some_and(|s| s.len() == 6 && s.bytes().all(|c| c.is_ascii_alphanumeric()))
    {
        return;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !handle.is_null() {
            WaitForSingleObject(handle, 20000);
            CloseHandle(handle);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let stage = exe.with_file_name(dir);
        if !fs::symlink_metadata(&stage).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink()) {
            return;
        }
        for name in PROGRAMS {
            let _ = fs::remove_file(stage.join(format!("{name}.old")));
        }
        let _ = fs::remove_dir(stage);
    }
}
