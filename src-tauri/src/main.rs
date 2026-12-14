#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod bridge;
mod codex;
use desktop_work_partner::{access, clients, flow, space};
mod update;
use anyhow::{bail, ensure, Context, Result};
use desktop_work_partner::{link, shortcut, store::*};
use serde_json::{json, Value};
use std::{path::PathBuf, sync::Mutex};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, WebviewWindow,
};
const SKILL: &str = include_str!("../../skills/workpartner/SKILL.md");
fn install(home: &std::path::Path, exe: &std::path::Path, agent: &str) -> Result<PathBuf> {
    let client = if agent == "agy" { "antigravity" } else { agent };
    install_for(home, exe, client, agent, false)
}
fn install_for(
    home: &std::path::Path,
    exe: &std::path::Path,
    client: &str,
    agent: &str,
    export: bool,
) -> Result<PathBuf> {
    use std::io::Write;
    let dest = if export {
        home.to_owned()
    } else {
        let dir = clients::skill(client).context("请使用导出 Skill")?;
        let places = if std::env::var_os("DWP_HOME").is_some() || cfg!(test) {
            agent_hud_platform::hud_tools::Places::new(home, &Default::default())
        } else {
            agent_hud_platform::hud_tools::Places::current(home)
        };
        let base = match client {
            "claude" => places.claude.join("skills"),
            "deepseek" => places.deepseek.join("skills"),
            _ => home.join(dir),
        };
        ensure!(base.is_absolute(), "无效的 Skill 目录");
        base.join("workpartner")
    };
    ensure!(exe.is_file(), "请将 dwp.exe 与 WorkPartner 放在同一目录");
    std::fs::create_dir_all(&dest)?;
    let path = dest.join("SKILL.md");
    let shell = exe.to_string_lossy().replace('\'', "''");
    let recipient = if agent == "claude" { "codex" } else { "claude" };
    let fallback = if shortcut::enabled(home, exe) {
        r#"& "$HOME\.workpartner\bin\dwp.exe""#.to_string()
    } else {
        format!("& '{shell}'")
    };
    let usage = format!(
        "本机成员 ID 为 {agent}。优先直接使用 dwp。若 PowerShell 找不到命令，可用 {fallback} 代替 dwp。未注册时请用户先在「成员与互动」添加 {agent}。"
    );
    let render_template = |template: &str, usage: &str| {
        template
            .replace("下文以 codex 为例。", usage)
            .replace("--as codex", &format!("--as {agent}"))
            .replace("--to claude", &format!("--to {recipient}"))
    };
    let render = |usage: &str| render_template(SKILL, usage);
    let local = render(&usage);
    let mut file = tempfile::NamedTempFile::new_in(&dest)?;
    file.write_all(local.as_bytes())?;
    if path.exists() {
        let original = std::fs::read_to_string(&path)?;
        let legacy = format!(
            "本机默认成员为 {agent}。在 Windows PowerShell 中用 & '{shell}' 代替下文的 dwp 命令。"
        );
        let long=format!("本机成员 ID 为 {agent}。优先直接使用 dwp。若 PowerShell 找不到命令，可用 & '{shell}' 代替 dwp。未注册时请用户先在「成员与互动」添加 {agent}。");
        let normalize = |s: &str| s.replace("\r\n", "\n");
        ensure!(
            normalize(&original) != normalize(&local),
            "当前 Skill 已是最新版本"
        );
        ensure!(
            [&legacy, &long, &usage].iter().any(|hint| [
                SKILL,
                include_str!("skill-v05.md"),
                include_str!("skill-v04.md")
            ]
            .iter()
            .any(|template| normalize(&original) == normalize(&render_template(template, hint)))),
            "已有其他内容的同名 Skill，已保留原文件"
        );
        file.persist(&path)?;
    } else {
        file.persist_noclobber(&path)?;
    }
    Ok(path)
}
struct Node(Mutex<Store>);
fn show(app: &AppHandle, section: &str) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        let _ = w.emit("navigate", section);
    }
}
fn arg<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str().with_context(|| format!("缺少 {k}"))
}
fn api(app: &AppHandle, s: &Store, action: &str, v: Value) -> Result<Value> {
    let mut data = Value::Null;
    match action {
        "snapshot" => return s.snapshot(),
        "access" => access::change(s, serde_json::from_value(v)?)?,
        "source_start" => {
            data = json!(access::prepare(
                s,
                arg(&v, "slot")?,
                arg(&v, "device")?,
                v["minutes"].as_i64().context("请选择时长")?,
                &v["screen"]
            )?)
        }
        "source_live" => access::heartbeat(s, arg(&v, "id")?)?,
        "source_stop" => access::stop(s, arg(&v, "id")?),
        "screen" => space::publish(s, arg(&v, "id")?, arg(&v, "op")?, v["image"].as_str())?,
        "track" => s.track(arg(&v, "member")?, arg(&v, "client")?, arg(&v, "thread")?)?,
        "delegate" => {
            let dest = s.delegate("user", arg(&v, "role")?)?;
            data = json!(s.send(Send {
                sender: "user".into(),
                dest,
                text: arg(&v, "text")?.into(),
                ..Default::default()
            })?);
        }
        "unshare" => space::share(s, arg(&v, "slot")?, arg(&v, "device")?, None, false)?,
        "eye_get" | "eye_set" => {
            let key = format!("eye-design:{}", arg(&v, "key")?);
            ensure!(key.len() <= 512, "成员标识过长");
            if action == "eye_get" {
                if let Some(saved) = s.get(&key)? {
                    data = serde_json::from_str(&saved)?;
                }
            } else {
                let look = &v["look"];
                let encoded = serde_json::to_string(look)?;
                ensure!(
                    encoded.len() <= 1024 * 1024 && look.as_array().is_some_and(|a| a.len() == 2),
                    "眼睛样式无效或过大"
                );
                for eye in look.as_array().unwrap() {
                    for layer in [&eye["frame"], &eye["pupil"]] {
                        ensure!(
                            layer["w"].is_number()
                                && layer["h"].is_number()
                                && (layer["image"].is_null()
                                    || layer["image"]
                                        .as_str()
                                        .is_some_and(|s| s.starts_with("data:image/png;base64,"))),
                            "眼睛图层格式错误"
                        );
                    }
                }
                s.put(&key, &encoded)?
            }
        }
        "set_client" => s.set_client(arg(&v, "agent")?, arg(&v, "client")?)?,
        "bind_session" => {
            s.bind_session(arg(&v, "agent")?, arg(&v, "client")?, arg(&v, "thread")?)?
        }
        "client_skill" => {
            let agent = arg(&v, "agent")?;
            let client = arg(&v, "client")?;
            ensure!(
                agent != "user" && s.known(agent)? && clients::supported(client),
                "未知成员或客户端"
            );
            let exe = std::env::current_exe()?.with_file_name("dwp.exe");
            let export = v["export"] == true;
            let home = if export {
                s.root.join("skills").join(agent).join("workpartner")
            } else {
                bridge::home()?
            };
            data = json!(install_for(&home, &exe, client, agent, export)?)
        }
        "codex_wake" => {
            s.codex_wake(arg(&v, "agent")?, arg(&v, "thread")?, v["enabled"] == true)?
        }
        "codex_bind" => s.bind_codex(arg(&v, "agent")?, arg(&v, "thread")?)?,
        "agent" => {
            let id = arg(&v, "id")?;
            s.save_agent(id, arg(&v, "name")?, arg(&v, "role")?)?;
            if let Some(client) = v["client"].as_str() {
                s.set_client(id, client)?
            }
        }
        "pref" => s.set_pref(arg(&v, "key")?, v["value"].clone())?,
        "send" => {
            let mut input: Send = serde_json::from_value(v)?;
            input.sender = "user".into();
            input.session = None;
            let sent = s.send(input)?;
            if let Some(parent) = &sent.parent {
                let _ = s.mark(parent, "user", None);
            }
            data = json!(sent)
        }
        "read" => s.mark(arg(&v, "id")?, "user", None)?,
        "link" => data = json!(link::config(s, arg(&v, "mode")?, arg(&v, "value")?)?),
        "code" => {
            let slot = v["slot"].as_str().unwrap_or("peer");
            ensure!(
                s.peer(slot, "mode")?.as_deref() == Some("host"),
                "请先创建连接"
            );
            data = json!(format!(
                "{}#{}",
                s.peer(slot, "addr")?.unwrap_or_default(),
                s.peer(slot, "secret")?.unwrap_or_default()
            ))
        }
        "system" => {
            let exe = std::env::current_exe()?.with_file_name("dwp.exe");
            let paths = std::env::var_os("PATH").unwrap_or_default();
            let detected: Vec<_> = ["codex", "claude", "agy"]
                .into_iter()
                .filter(|id| {
                    std::env::split_paths(&paths).any(|dir| {
                        ["exe", "cmd", "ps1"]
                            .iter()
                            .any(|ext| dir.join(format!("{id}.{ext}")).is_file())
                    })
                })
                .collect();
            let short = dirs::home_dir().is_some_and(|home| shortcut::enabled(&home, &exe));
            data = json!({"cli":exe,"root":s.root,"found":detected,"version":env!("CARGO_PKG_VERSION"),"short":short})
        }
        "shortcut" => {
            let home = dirs::home_dir().context("找不到个人目录")?;
            let exe = std::env::current_exe()?.with_file_name("dwp.exe");
            shortcut::configure(&home, &exe, v["enable"].as_bool().context("无效设置")?)?;
        }
        "install" => {
            let home = bridge::home()?;
            let exe = std::env::current_exe()?.with_file_name("dwp.exe");
            data = json!(install(&home, &exe, arg(&v, "agent")?)?)
        }
        "main" => show(app, arg(&v, "section")?),
        "quit" => app.exit(0),
        _ => bail!("未知操作"),
    }
    Ok(data)
}
#[tauri::command]
fn paste_png(request: tauri::ipc::Request<'_>) -> Result<PathBuf, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("缺少图片数据".into());
    };
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") || bytes.len() > MAX_BYTES {
        return Err("请粘贴 16 MiB 以内的 PNG 截图".into());
    }
    let path = root_dir().join("clipboard");
    std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    let file = path.join(format!("截图-{}.png", now()));
    std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
    Ok(file)
}
#[tauri::command]
fn call(
    app: AppHandle,
    window: WebviewWindow,
    node: tauri::State<Node>,
    action: String,
    data: Value,
) -> Result<Value, String> {
    if (matches!(action.as_str(), "access" | "source_start" | "source_live")
        || (action == "screen" && matches!(data["op"].as_str(), Some("start" | "frame"))))
        && window.label() != "main"
    {
        return Err("请在主窗口管理分享".into());
    }
    if action == "screen" && data["op"] == "visible" && window.label() != "dock" {
        return Err("缺少刘海指示".into());
    }
    let s = node.0.lock().map_err(|_| "存储忙".to_string())?;
    api(&app, &s, &action, data).map_err(|e| format!("{e:#}"))
}
#[tauri::command]
async fn transcript(client: String, thread: String) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        clients::inspect(&client, Some(&thread)).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn share_folder(
    slot: String,
    device: String,
    write: bool,
    actor: String,
) -> Result<(), String> {
    let Some(selected) = rfd::AsyncFileDialog::new().pick_folder().await else {
        return Ok(());
    };
    Store::local()
        .and_then(|s| space::share(&s, &slot, &device, Some((selected.path(), &actor)), write))
        .map_err(|e| e.to_string())
}
#[tauri::command]
async fn remote_request(slot: String, mut body: Value) -> Result<Value, String> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    if body["op"] == "upload" {
        let Some(file) = rfd::AsyncFileDialog::new().pick_file().await else {
            return Ok(Value::Null);
        };
        if !file
            .path()
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= MAX_BYTES as u64)
        {
            return Err("文件过大，最多 16 MiB".into());
        }
        let path = body["path"].as_str().unwrap_or("");
        body = json!({"op":"write","path":format!("{}{}",path,file.file_name()),"data":STANDARD.encode(file.read().await)});
    }
    let download = body["op"] == "download";
    if download {
        body["op"] = json!("read");
    }
    let name = body["path"]
        .as_str()
        .unwrap_or("")
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_owned();
    let result = tauri::async_runtime::spawn_blocking(move || {
        Store::local()
            .and_then(|s| space::desktop_request(&s, &slot, body))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    if download {
        let bytes = STANDARD
            .decode(result["data"].as_str().ok_or("文件无效")?)
            .map_err(|e| e.to_string())?;
        if let Some(out) = rfd::AsyncFileDialog::new()
            .set_file_name(name)
            .save_file()
            .await
        {
            out.write(&bytes).await.map_err(|e| e.to_string())?;
        }
        return Ok(Value::Null);
    }
    Ok(result)
}
#[tauri::command]
async fn pick(images: bool) -> Vec<PathBuf> {
    let mut picker = rfd::AsyncFileDialog::new();
    if images {
        picker = picker.add_filter("图片", &["png", "jpg", "jpeg", "gif", "webp", "bmp"])
    }
    picker
        .pick_files()
        .await
        .unwrap_or_default()
        .iter()
        .map(|f| f.path().to_owned())
        .collect()
}
#[tauri::command]
async fn export_file(id: String, index: usize) -> Result<bool, String> {
    let (name, bytes) = (|| -> Result<_> {
        if id == "skill" {
            return Ok(("SKILL.md".to_string(), SKILL.as_bytes().to_vec()));
        }
        let s = Store::local()?;
        let m = s.message(&id)?;
        let f = m.files.get(index).context("附件不存在")?;
        Ok((f.name.clone(), s.read_file(f)?))
    })()
    .map_err(|e| e.to_string())?;
    if let Some(file) = rfd::AsyncFileDialog::new()
        .set_file_name(name)
        .save_file()
        .await
    {
        file.write(&bytes).await.map_err(|e| e.to_string())?;
        Ok(true)
    } else {
        Ok(false)
    }
}
#[tauri::command]
fn anchor(window: WebviewWindow, edge: String, monitor: usize) -> Result<(), String> {
    (|| -> Result<()> {
        ensure!(window.label() == "dock", "仅悬浮窗可停靠");
        let m = window
            .available_monitors()?
            .into_iter()
            .nth(monitor)
            .or(window.primary_monitor()?)
            .context("无显示器")?;
        let area = m.work_area();
        let scale = m.scale_factor();
        let w = ((540. * scale).round() as u32).min(area.size.width);
        let h = ((590. * scale).round() as u32).min(area.size.height);
        let dx = area.size.width - w;
        let dy = area.size.height - h;
        let (x, y) = match edge.as_str() {
            "l" => (0, dy / 2),
            "r" => (dx, dy / 2),
            _ => (dx / 2, 0),
        };
        window.set_position(tauri::PhysicalPosition::new(
            area.position.x + x as i32,
            area.position.y + y as i32,
        ))?;
        window.set_size(tauri::PhysicalSize::new(w, h))?;
        Ok(())
    })()
    .map_err(|e| e.to_string())
}
#[tauri::command]
fn monitors(window: WebviewWindow) -> Vec<String> {
    window
        .available_monitors()
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .map(|(i, m)| {
            format!(
                "显示器 {} · {} × {}",
                i + 1,
                m.size().width,
                m.size().height
            )
        })
        .collect()
}
#[tauri::command]
fn focus_editor(window: WebviewWindow, active: bool) {
    if window.label() == "dock" {
        let _ = window.set_focusable(active);
        if active {
            let _ = window.set_focus();
        }
    }
}
#[tauri::command]
fn region(
    window: WebviewWindow,
    polygon: Vec<[i32; 2]>,
    boxes: Vec<[i32; 4]>,
) -> Result<(), String> {
    if window.label() != "dock" || polygon.len() < 3 || polygon.len() > 512 || boxes.len() > 30 {
        return Err("无效轮廓".into());
    }
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::{Foundation::POINT, Graphics::Gdi::*};
        let hwnd = window.hwnd().map_err(|e| e.to_string())?.0;
        let points: Vec<_> = polygon.into_iter().map(|[x, y]| POINT { x, y }).collect();
        let mask = CreatePolygonRgn(points.as_ptr(), points.len() as i32, WINDING);
        if mask.is_null() {
            return Err("无法创建刘海轮廓".into());
        }
        for [x, y, r, b] in boxes {
            let rect = CreateRectRgn(x, y, r, b);
            if !rect.is_null() {
                CombineRgn(mask, mask, rect, RGN_OR);
                DeleteObject(rect);
            }
        }
        // Windows owns the region after a successful SetWindowRgn.
        if SetWindowRgn(hwnd, mask, 1) == 0 {
            DeleteObject(mask);
            return Err("无法更新刘海轮廓".into());
        }
    }
    if !window.is_visible().unwrap_or(true) {
        window.show().map_err(|e| e.to_string())?
    }
    Ok(())
}
fn main() {
    #[cfg(windows)]
    update::after_update();
    let db = Store::local().expect("无法打开 WorkPartner 数据");
    let mut context = tauri::generate_context!();
    if std::env::var_os("DWP_HOME").is_some() {
        // Keep isolated data directories (including tests) independent of the normal app.
        let device = db.device().expect("无法读取设备标识");
        context
            .config_mut()
            .identifier
            .push_str(&format!(".profile-{device}"));
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show(app, "home")
        }))
        .manage(Node(Mutex::new(db)))
        .invoke_handler(tauri::generate_handler![
            bridge::adapter,
            codex::codex_threads,
            update::check_update,
            update::install_update,
            call,
            transcript,
            share_folder,
            remote_request,
            pick,
            paste_png,
            export_file,
            anchor,
            monitors,
            focus_editor,
            region
        ])
        .setup(|app| {
            let home = MenuItem::with_id(app, "home", "打开 WorkPartner", true, None::<&str>)?;
            let look = MenuItem::with_id(app, "appearance", "外观与停靠", true, None::<&str>)?;
            let actors = MenuItem::with_id(app, "agents", "成员与互动", true, None::<&str>)?;
            let link = MenuItem::with_id(app, "link", "设备连接", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "exit", "退出 WorkPartner", true, None::<&str>)?;
            let update = MenuItem::with_id(app, "update", "检查更新", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&home, &look, &actors, &link, &update, &quit])?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .menu(&menu)
                .tooltip("WorkPartner")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| {
                    let id = e.id.as_ref();
                    if id == "exit" {
                        app.exit(0)
                    } else {
                        show(app, id)
                    }
                })
                .on_tray_icon_event(|tray, e| {
                    if matches!(
                        e,
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        }
                    ) {
                        show(tray.app_handle(), "appearance")
                    }
                })
                .build(app)?;
            let dock = app.get_webview_window("dock").unwrap();
            dock.set_focusable(false)?;
            if !std::env::args().any(|x| x == "--tray") {
                app.get_webview_window("main").unwrap().show()?
            }
            link::worker();
            flow::worker();
            codex::worker();
            Ok(())
        })
        .on_window_event(|win, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if win.label() == "main" {
                    space::revoke("")
                }
                let _ = win.hide();
            }
        })
        .run(context)
        .expect("无法启动 WorkPartner");
}
#[test]
fn client_skills_in_empty_profile() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let exe = std::env::current_exe()?;
    let mut count = 0;
    for client in clients::catalog(false)?.as_array().unwrap() {
        let id = client["id"].as_str().unwrap();
        let dir = temp.path().join(id);
        let export = clients::skill(id).is_none();
        let path = install_for(&dir, &exe, id, "studio-two", export)?;
        ensure!(path.starts_with(&dir), "unexpected location");
        ensure!(
            std::fs::read_to_string(&path)?.contains("dwp --as studio-two inbox"),
            "wrong member"
        );
        std::fs::write(&path, "custom")?;
        assert!(install_for(&dir, &exe, id, "studio-two", export).is_err());
        assert_eq!(std::fs::read_to_string(&path)?, "custom");
        count += 1;
    }
    assert_eq!(count, 33);
    Ok(())
}
#[test]
fn isolated_install_does_not_overwrite() -> Result<()> {
    let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let exe = std::env::current_exe()?;
    for id in ["codex", "claude", "agy"] {
        let path = install(&root, &exe, id)?;
        let content = std::fs::read_to_string(&path)?;
        ensure!(
            content.contains(&format!("--as {id} inbox")),
            "成员配置错误"
        );
        ensure!(
            !content.contains(&format!("--to {id} ")),
            "示例不能发给自己"
        );
        ensure!(install(&root, &exe, id).is_err(), "不允许覆盖已有 Skill");
        let shell = exe.to_string_lossy().replace('\'', "''");
        let old = include_str!("skill-v05.md").replace("下文以 codex 为例。",&format!("本机默认成员为 {id}。在 Windows PowerShell 中用 & '{shell}' 代替下文的 dwp 命令。"))
            .replace("--as codex",&format!("--as {id}"))
            .replace("--to claude",if id=="claude"{"--to codex"}else{"--to claude"});
        std::fs::write(&path, old)?;
        install(&root, &exe, id)?;
        assert_eq!(std::fs::read_to_string(&path)?, content);
        std::fs::write(&path, "user customized")?;
        assert!(install(&root, &exe, id).is_err());
        assert_eq!(std::fs::read_to_string(path)?, "user customized");
    }
    std::fs::remove_dir_all(root)?;
    Ok(())
}
