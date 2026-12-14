//! Optional per-peer resources. Only the local desktop can select a directory or
//! start a capture. Remote requests cannot supply a host path or run a command.
use crate::{
    access::{self, device as device_key, Files, Rules, Screen},
    store::*,
};
use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};
pub const WIRE: usize = 24 * 1024 * 1024;

#[derive(Deserialize, Serialize)]
pub struct Request {
    id: String,
    actor: String,
    body: Value,
    #[serde(default)]
    desktop: bool,
}
pub fn take(s: &Store, slot: &str) -> Result<Option<Request>> {
    let row:Option<String>=s.db.query_row("SELECT body FROM requests WHERE slot=? AND device=? AND expires>? AND answer IS NULL AND body IS NOT NULL ORDER BY rowid LIMIT 1",params![slot,device_key(s,slot)?,now()],|r|r.get(0)).optional()?;
    if let Some(body) = row {
        let req: Request = serde_json::from_str(&body)?;
        // At most one attempt. A disconnect during write requires re-reading the file.
        if s.db.execute(
            "UPDATE requests SET body=NULL WHERE id=? AND body IS NOT NULL",
            [&req.id],
        )? == 1
        {
            return Ok(Some(req));
        }
    }
    Ok(None)
}
pub fn finish(s: &Store, slot: &str, req: &Request, res: &Value) -> Result<()> {
    s.db.execute(
        "UPDATE requests SET answer=? WHERE id=? AND slot=? AND device=?",
        params![res.to_string(), req.id, slot, device_key(s, slot)?],
    )?;
    Ok(())
}
pub fn request(s: &Store, slot: &str, actor: &str, body: Value) -> Result<Value> {
    submit(s, slot, actor, body, false)
}
pub fn desktop_request(s: &Store, slot: &str, body: Value) -> Result<Value> {
    submit(s, slot, "user", body, true)
}
fn submit(s: &Store, slot: &str, actor: &str, body: Value, desktop: bool) -> Result<Value> {
    ensure!(s.known(actor)?, "未注册的成员");
    if slot == "local" {
        ensure!(
            matches!(body["op"].as_str(), Some("watch" | "frame" | "stop")) && actor != "user",
            "本机仅支持成员申请观看"
        );
    } else {
        ensure!(s.online(slot), "设备离线，请检查两端 WorkPartner");
        ensure!(
            s.peer(slot, "version")?.as_deref() == Some("2"),
            "请先升级对端 WorkPartner"
        );
    }
    let req = Request {
        id: uuid::Uuid::new_v4().simple().to_string(),
        actor: actor.into(),
        desktop,
        body,
    };
    let encoded = serde_json::to_string(&req)?;
    ensure!(encoded.len() < WIRE - 1024 * 1024, "请求过大");
    s.db.execute(
        "INSERT INTO requests VALUES(?,?,?,?,?,NULL)",
        params![req.id, slot, device_key(s, slot)?, encoded, now() + 30000],
    )?;
    for _ in 0..150 {
        std::thread::sleep(Duration::from_millis(200));
        let row =
            s.db.query_row("SELECT answer FROM requests WHERE id=?", [&req.id], |r| {
                r.get::<_, Option<String>>(0)
            })
            .optional()?
            .context("请求已取消或超时，请重新核对远程内容")?;
        if let Some(raw) = row {
            s.db.execute("DELETE FROM requests WHERE id=?", [&req.id])?;
            let mut value: Value = serde_json::from_str(&raw)?;
            if let Some(msg) = value["error"].as_str() {
                bail!("{msg}")
            }
            return Ok(value["data"].take());
        }
    }
    bail!("等待超时，操作结果未知，请重新读取后核对")
}
pub fn answer(s: &Store, slot: &str, r: &Request) -> Value {
    match process(s, slot, &r.actor, &r.body, r.desktop) {
        Ok(data) => json!({"data":data}),
        Err(e) => json!({"error":e.to_string()}),
    }
}
fn check_name(part: &str) -> Result<()> {
    let stem = part
        .split('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    ensure!(
        !part.is_empty()
            && !part.ends_with([' ', '.'])
            && !part
                .chars()
                .any(|c| c.is_control() || "\\/:*?\"<>|".contains(c))
            && !matches!(
                stem.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            )
            && !((stem.starts_with("COM") || stem.starts_with("LPT"))
                && stem.chars().count() == 4
                && stem.ends_with(|c: char| c.is_ascii_digit() || "¹²³".contains(c))),
        "不支持的路径或文件名"
    );
    Ok(())
}
fn safe(root: &Path, path: &str) -> Result<PathBuf> {
    let mut out = root.to_path_buf();
    ensure!(
        path.len() <= 2048 && root.canonicalize()? == root && root.is_dir(),
        "共享目录不可用"
    );
    if path.is_empty() {
        return Ok(out);
    }
    for part in path.split('/') {
        check_name(part)?;
        out.push(part);
        match fs::symlink_metadata(&out) {
            Ok(meta) => ensure!(
                meta.file_attributes() & 0x400 == 0 && out.canonicalize()?.starts_with(root),
                "不支持链接或重解析点"
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(out)
}
pub fn share(
    s: &Store,
    slot: &str,
    device: &str,
    root: Option<(&Path, &str)>,
    write: bool,
) -> Result<()> {
    let tx = s.write_tx()?;
    ensure!(
        slot != "local" && device_key(s, slot)? == device,
        "设备已变更"
    );
    access::reset_files(s, slot, root.map(|(_, actor)| actor), write)?;
    if let Some((path, _)) = root {
        let p = path.canonicalize()?;
        ensure!(
            p.is_dir()
                && p.parent().is_some()
                && !s.root.canonicalize()?.starts_with(&p)
                && !p.starts_with(s.root.canonicalize()?)
                && p.to_string_lossy().starts_with(r"\\?\")
                && !p.to_string_lossy().starts_with(r"\\?\UNC\"),
            "请选择本机独立子目录，避开 WorkPartner 数据目录"
        );
        s.put(&format!("{slot}_share"), p.to_str().context("无效目录")?)?;
        s.put(&format!("{slot}_write"), if write { "1" } else { "0" })?;
    } else {
        tx.execute(
            "DELETE FROM config WHERE k IN (?,?)",
            [format!("{slot}_share"), format!("{slot}_write")],
        )?;
    }
    tx.commit()?;
    Ok(())
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn read(path: &Path) -> Result<Vec<u8>> {
    let meta = path.metadata()?;
    ensure!(
        meta.is_file() && meta.len() <= MAX_BYTES as u64,
        "只支持不超过 16 MiB 的文件"
    );
    let data = fs::read(path)?;
    ensure!(data.len() <= MAX_BYTES, "文件过大");
    Ok(data)
}
static FS_LOCK: Mutex<()> = Mutex::new(());
#[cfg(test)]
fn serve(s: &Store, slot: &str, actor: &str, body: &Value) -> Result<Value> {
    process(s, slot, actor, body, true)
}
fn process(s: &Store, slot: &str, actor: &str, body: &Value, desktop: bool) -> Result<Value> {
    ensure!(access::member(s, slot, actor)?, "未识别的访问者");
    let op = body["op"].as_str().context("缺少操作")?;
    if matches!(op, "watch" | "frame" | "stop") {
        return watch(s, slot, actor, body, desktop);
    }
    let _guard = FS_LOCK.lock().map_err(|_| anyhow::anyhow!("文件忙"))?;
    // Read the folder, its write ceiling and the actor rule from one snapshot.
    // For mutations, serialize this check and the file operation against revocation.
    let tx = if matches!(op, "mkdir" | "write") {
        s.write_tx()?
    } else {
        s.db.unchecked_transaction()?
    };
    let root = PathBuf::from(s.peer(slot, "share")?.context("对端没有向本机共享目录")?);
    let rules = Rules::load(s, slot)?;
    ensure!(
        actor != "user" || desktop || !rules.files_scoped(),
        "请使用新版桌面端或指定已授权的 Agent 身份"
    );
    let level = rules.files(actor, s.peer(slot, "write")?.as_deref() == Some("1"));
    ensure!(level != Files::Deny, "分享方已禁止此身份访问目录");
    let writable = level == Files::Write;
    let relative = body["path"].as_str().unwrap_or("");
    let path = safe(&root, relative)?;
    match op {
        "list" => {
            let mut entries = vec![];
            for file in fs::read_dir(path)? {
                let file = file?;
                let Some(name) = file.file_name().to_str().map(str::to_owned) else {
                    continue;
                };
                if check_name(&name).is_err() {
                    continue;
                }
                let m = fs::symlink_metadata(file.path())?;
                if m.file_attributes() & 0x400 != 0 {
                    continue;
                }
                entries.push(json!({"name":name,"dir":m.is_dir(),"bytes":m.len()}));
                ensure!(entries.len() <= 10000, "单个目录超过一万项");
            }
            entries.sort_by_key(|e| (e["dir"] != true, e["name"].as_str().unwrap().to_lowercase()));
            Ok(json!({"items":entries,"write":writable}))
        }
        "read" => {
            let bytes = read(&path)?;
            Ok(json!({"hash":digest(&bytes),"data":BASE64.encode(bytes)}))
        }
        "mkdir" | "write" => {
            ensure!(writable, "共享目录只读");
            ensure!(!relative.is_empty(), "请选择子路径");
            if op == "mkdir" {
                fs::create_dir(path)?;
                tx.commit()?;
                return Ok(json!({"created":true}));
            }
            let data = BASE64.decode(body["data"].as_str().context("缺少文件内容")?)?;
            ensure!(data.len() <= MAX_BYTES, "文件超过 16 MiB");
            let mut temp = tempfile::NamedTempFile::new_in(path.parent().context("缺少上级目录")?)?;
            temp.write_all(&data)?;
            temp.as_file().sync_all()?;
            ensure!(
                safe(&root, relative)? == path
                    && s.peer(slot, "write")?.as_deref() == Some("1")
                    && s.peer(slot, "share")?.as_deref() == root.to_str(),
                "共享已变更"
            );
            if let Some(hash) = body["hash"].as_str() {
                ensure!(
                    hash == digest(&read(&path)?),
                    "远程文件已有变更，请重新打开再保存"
                );
                temp.persist(path).map_err(|e| e.error)?;
            } else {
                temp.persist_noclobber(path)
                    .context("无法创建，可能已存在同名文件")?;
            }
            tx.commit()?;
            Ok(json!({"hash":digest(&data),"bytes":data.len()}))
        }
        _ => bail!("不支持该操作"),
    }
}

// A session belongs to exactly one peer and actor. No capture API on the wire.
// Native frames are captured only after this session has a visible local indicator.
struct Watch {
    root: PathBuf,
    slot: String,
    actor: String,
    id: String,
    expires: i64,
    active: bool,
    source: Option<String>,
    indicated: i64,
    last_capture: Option<std::time::Instant>,
    last: i64,
}
static LIVE: Mutex<Option<Watch>> = Mutex::new(None);
fn stale(s: &Store, w: &Watch) -> bool {
    w.expires <= now()
        || (w.slot != "local" && !s.online(&w.slot))
        || {
            let actor = w.actor.rsplit('/').next().unwrap_or_default();
            let policy = Rules::load(s, &w.slot)
                .map(|r| r.screen(actor))
                .unwrap_or(Screen::Deny);
            policy == Screen::Deny
                || !access::member(s, &w.slot, actor).unwrap_or(false)
                || (w.source.is_some()
                    && (policy != Screen::Auto || access::source(s, &w.slot) != w.source))
        }
        || (w.active && now() - w.last > 6500)
}
// Closing the main window revokes all grants. Peer events affect only their own profile.
pub fn revoke(target: Option<(&Store, &str)>) {
    access::revoke(target);
    if let Ok(mut live) = LIVE.lock() {
        if live
            .as_ref()
            .is_some_and(|w| target.is_none_or(|(s, slot)| w.root == s.root && w.slot == slot))
        {
            *live = None
        }
    }
}
pub fn screen_status(s: &Store) -> Result<Value> {
    let mut live = LIVE.lock().unwrap();
    if let Some(w) = live.as_ref().filter(|w| w.root == s.root) {
        if !stale(s, w) {
            return Ok(
                json!({"id":w.id,"actor":w.actor,"expires":w.expires,"active":w.active,"source":w.source}),
            );
        }
        *live = None;
    }
    Ok(Value::Null)
}
fn watch(s: &Store, slot: &str, actor: &str, b: &Value, desktop: bool) -> Result<Value> {
    let local = slot == "local";
    let full = if local {
        actor.to_owned()
    } else {
        format!("{slot}/{actor}")
    };
    let policy = Rules::load(s, slot)?.screen(actor);
    ensure!(
        (local || s.online(slot)) && policy != Screen::Deny,
        "分享方已禁止此身份观看"
    );
    let mut live = LIVE.lock().unwrap();
    if live
        .as_ref()
        .is_some_and(|w| w.root == s.root && stale(s, w))
    {
        *live = None
    }
    if b["op"] == "watch" {
        ensure!(live.is_none(), "对端正在处理观看请求");
        let id = uuid::Uuid::new_v4().simple().to_string();
        let source = if policy == Screen::Auto && (actor != "user" || desktop) {
            access::source(s, slot)
        } else {
            None
        };
        let auto = source.is_some();
        *live = Some(Watch {
            root: s.root.clone(),
            slot: slot.into(),
            actor: full,
            id: id.clone(),
            expires: now() + if auto { 60000 } else { 45000 },
            active: auto,
            source,
            indicated: 0,
            last_capture: None,
            last: now(),
        });
        return Ok(json!({"id":id}));
    }
    let w = live
        .as_mut()
        .filter(|w| w.root == s.root && w.slot == slot && w.actor == full && b["id"] == w.id)
        .context("分享已结束或对方未同意")?;
    if b["op"] == "stop" {
        *live = None;
        return Ok(json!({}));
    }
    if !w.active
        || !indicated(w)
        || w.last_capture
            .is_some_and(|at| at.elapsed() < Duration::from_millis(1000))
    {
        return Ok(json!({"active":w.active,"image":null}));
    }
    let id = w.id.clone();
    w.last_capture = Some(std::time::Instant::now());
    w.last = now();
    // Let the sharing device stop viewing during a slow capture or JPEG encode.
    drop(live);
    let image = crate::capture::frame();
    let mut live = LIVE.lock().unwrap();
    let w = live
        .as_ref()
        .filter(|w| w.id == id && w.root == s.root)
        .context("分享已停止")?;
    if stale(s, w) || !indicated(w) {
        *live = None;
        bail!("分享已停止");
    }
    match image {
        Ok(data) => Ok(json!({"active":true,"image":data})),
        Err(err) => {
            *live = None;
            Err(err)
        }
    }
}
fn indicated(w: &Watch) -> bool {
    w.indicated > 0 && (0..4000).contains(&(now() - w.indicated))
}
pub fn publish(s: &Store, id: &str, op: &str) -> Result<()> {
    let mut live = LIVE.lock().unwrap();
    let w = live
        .as_mut()
        .filter(|w| w.root == s.root && w.id == id)
        .context("请求已结束")?;
    if op == "stop" {
        if let Some(source) = &w.source {
            access::stop(s, source);
        }
        *live = None;
        return Ok(());
    }
    ensure!(!stale(s, w), "请求已过期");
    match op {
        "start" if !w.active => {
            w.active = true;
            w.expires = now() + 60000;
        }
        "visible" if w.active => {
            w.indicated = now();
            return Ok(());
        }
        _ => bail!("分享状态已变更"),
    }
    w.last = now();
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scoped_files_and_consent() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let s = Store::open(tmp.path())?;
        let shared = tempfile::tempdir()?;
        s.put("peer_id", "a")?;
        share(&s, "peer", "a", Some((shared.path(), "user")), false)?;
        let run = |b: Value| serve(&s, "peer", "user", &b);
        let write = json!({"op":"write","path":"a.txt","data":"YQ=="});
        assert!(run(write.clone()).is_err());
        share(&s, "peer", "a", Some((shared.path(), "user")), true)?;
        let rev = run(write.clone())?;
        assert!(run(write).is_err());
        for path in ["../a", "a/../x", "a:b", "a.", "/root", "NUL.txt", "ab\\cd"] {
            assert!(run(json!({"op":"mkdir","path":path})).is_err())
        }
        let update = json!({"op":"write","path":"a.txt","data":"Yg==","hash":rev["hash"]});
        run(update.clone())?;
        assert!(run(update).is_err());
        assert_eq!(run(json!({"op":"read","path":"a.txt"}))?["data"], "Yg==");
        assert!(serve(&s, "peer2", "user", &json!({"op":"list"})).is_err());
        s.put("peer_mode", "host")?;
        s.put(
            "peer_agents",
            r#"[{"id":"art","name":"A","role":"","task":"","updated":0}]"#,
        )?;
        share(&s, "peer", "a", Some((shared.path(), "art")), false)?;
        assert!(run(json!({"op":"list"})).is_err());
        assert_eq!(
            serve(&s, "peer", "art", &json!({"op":"list"}))?["write"],
            false
        );
        assert!(serve(&s, "peer", "art", &json!({"op":"mkdir","path":"x"})).is_err());
        share(&s, "peer", "a", None, false)?;
        assert!(run(json!({"op":"list"})).is_err());
        s.put("peer_last", &now().to_string())?;
        assert!(serve(&s, "peer", "agent", &json!({"op":"watch"})).is_err());
        let req = run(json!({"op":"watch"}))?;
        let id = req["id"].as_str().unwrap();
        let frame = json!({"op":"frame","id":id});
        assert!(run(frame.clone())?["image"].is_null());
        assert!(publish(&s, id, "visible").is_err());
        publish(&s, id, "start")?;
        assert!(run(frame.clone())?["image"].is_null());
        let other = tempfile::tempdir()?;
        revoke(Some((&Store::open(other.path())?, "peer")));
        publish(&s, id, "visible")?;
        assert!(run(frame.clone())?["image"].is_string());
        assert!(run(frame.clone())?["image"].is_null());
        LIVE.lock().unwrap().as_mut().unwrap().indicated = now() - 5000;
        assert!(run(frame.clone())?["image"].is_null());
        publish(&s, id, "stop")?;
        assert!(run(frame).is_err());
        let set = |level: &str| {
            access::change(
                &s,
                serde_json::from_value(
                    json!({"slot":"peer","device":"a","actor":"user","resource":"screen","level":level}),
                )?,
            )
        };
        set("auto")?;
        let request = json!({"op":"watch"});
        run(request.clone())?;
        assert_eq!(screen_status(&s)?["active"], false);
        revoke(Some((&s, "peer")));
        let source = access::prepare(&s, "peer", "a", 15, &json!({"user":"auto"}))?;
        process(&s, "peer", "user", &request, false)?;
        assert_eq!(screen_status(&s)?["active"], false);
        let manual = screen_status(&s)?;
        publish(&s, manual["id"].as_str().unwrap(), "stop")?;
        let req = run(request.clone())?;
        assert_eq!(screen_status(&s)?["source"], source);
        assert_eq!(screen_status(&s)?["active"], true);
        let frame = json!({"op":"frame","id":req["id"]});
        assert!(run(frame.clone())?["image"].is_null());
        set("deny")?;
        assert!(access::source(&s, "peer").is_none());
        assert!(run(frame).is_err());
        assert!(run(request).is_err());
        Ok(())
    }
}
