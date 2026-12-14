//! Optional per-peer resources. Only the local desktop can select a directory or
//! start a capture. Remote requests cannot supply a host path or run a command.
use crate::store::*;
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
}
fn device_key(s: &Store, slot: &str) -> Result<String> {
    if slot == "local" {
        s.device()
    } else {
        s.peer(slot, "id")?.context("设备未配对")
    }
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
    match serve(s, slot, &r.actor, &r.body) {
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
pub fn share(s: &Store, slot: &str, device: &str, root: Option<&Path>, write: bool) -> Result<()> {
    let tx = s.write_tx()?;
    ensure!(device_key(s, slot)? == device, "设备已变更");
    if let Some(path) = root {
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
pub fn serve(s: &Store, slot: &str, actor: &str, body: &Value) -> Result<Value> {
    let op = body["op"].as_str().context("缺少操作")?;
    if matches!(op, "watch" | "frame" | "stop") {
        return watch(s, slot, actor, body);
    }
    let _guard = FS_LOCK.lock().map_err(|_| anyhow::anyhow!("文件忙"))?;
    let root = PathBuf::from(s.peer(slot, "share")?.context("对端没有向本机共享目录")?);
    let writable = s.peer(slot, "write")?.as_deref() == Some("1");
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
            Ok(json!({"hash":digest(&data),"bytes":data.len()}))
        }
        _ => bail!("不支持该操作"),
    }
}

// A session belongs to exactly one peer and actor. No capture API on the wire.
// A frame can only be published by the desktop after its user chose a source.
struct Watch {
    root: PathBuf,
    slot: String,
    actor: String,
    id: String,
    expires: i64,
    active: bool,
    indicated: i64,
    frame: Option<String>,
    last: i64,
}
static LIVE: Mutex<Option<Watch>> = Mutex::new(None);
fn allowed(s: &Store, actor: &str) -> Result<bool> {
    if actor.ends_with("/user") {
        return Ok(true);
    }
    let prefs: Value = serde_json::from_str(&s.get("prefs")?.unwrap_or_else(|| "{}".into()))?;
    Ok(prefs[format!("features-{}", actor)][5] == true)
}
fn stale(s: &Store, w: &Watch) -> bool {
    w.expires <= now()
        || (w.slot != "local" && !s.online(&w.slot))
        || !allowed(s, &w.actor).unwrap_or(false)
        || (w.active && now() - w.last > 6500)
}
pub fn revoke(slot: &str) {
    if let Ok(mut live) = LIVE.lock() {
        if live
            .as_ref()
            .is_some_and(|w| w.slot == slot || slot.is_empty())
        {
            *live = None
        }
    }
}
pub fn screen_status(s: &Store) -> Result<Value> {
    let mut live = LIVE.lock().unwrap();
    if let Some(w) = live.as_ref().filter(|w| w.root == s.root) {
        if !stale(s, w) {
            return Ok(json!({"id":w.id,"actor":w.actor,"expires":w.expires,"active":w.active}));
        }
        *live = None;
    }
    Ok(Value::Null)
}
fn watch(s: &Store, slot: &str, actor: &str, b: &Value) -> Result<Value> {
    let local = slot == "local";
    let full = if local {
        actor.to_owned()
    } else {
        format!("{slot}/{actor}")
    };
    ensure!(
        valid(actor)
            && (local || s.online(slot))
            && (actor == "user" || s.directory()?.iter().any(|a| a.id == full))
            && allowed(s, &full)?,
        "对端未允许此成员申请观看"
    );
    let mut live = LIVE.lock().unwrap();
    if live.as_ref().is_some_and(|w| stale(s, w)) {
        *live = None
    }
    if b["op"] == "watch" {
        ensure!(live.is_none(), "对端正在处理观看请求");
        let id = uuid::Uuid::new_v4().simple().to_string();
        *live = Some(Watch {
            root: s.root.clone(),
            slot: slot.into(),
            actor: full,
            id: id.clone(),
            expires: now() + 45000,
            active: false,
            indicated: 0,
            frame: None,
            last: 0,
        });
        return Ok(json!({"id":id}));
    }
    let w = live
        .as_ref()
        .filter(|w| w.root == s.root && w.actor == full && b["id"] == w.id)
        .context("分享已结束或对方未同意")?;
    if b["op"] == "stop" {
        *live = None;
        return Ok(json!({}));
    }
    Ok(json!({"image":if now()-w.indicated<4000 {w.frame.as_ref()}else{None},"active":w.active}))
}
pub fn publish(s: &Store, id: &str, op: &str, image: Option<&str>) -> Result<()> {
    let mut live = LIVE.lock().unwrap();
    let w = live
        .as_mut()
        .filter(|w| w.root == s.root && w.id == id)
        .context("请求已结束")?;
    if op == "stop" {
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
        "frame" if w.active => {
            let image = image.context("缺少画面")?;
            ensure!(
                image.starts_with("data:image/jpeg;base64,") && image.len() < 2000000,
                "画面格式错误"
            );
            w.frame = Some(image.into());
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
        share(&s, "peer", "a", Some(shared.path()), false)?;
        let run = |b: Value| serve(&s, "peer", "user", &b);
        let write = json!({"op":"write","path":"a.txt","data":"YQ=="});
        assert!(run(write.clone()).is_err());
        share(&s, "peer", "a", Some(shared.path()), true)?;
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
        share(&s, "peer", "a", None, false)?;
        assert!(run(json!({"op":"list"})).is_err());
        s.put("peer_last", &now().to_string())?;
        assert!(serve(&s, "peer", "agent", &json!({"op":"watch"})).is_err());
        let req = run(json!({"op":"watch"}))?;
        let id = req["id"].as_str().unwrap();
        let frame = json!({"op":"frame","id":id});
        assert!(run(frame.clone())?["image"].is_null());
        assert!(publish(&s, id, "frame", None).is_err());
        publish(&s, id, "start", None)?;
        publish(&s, id, "frame", Some("data:image/jpeg;base64,dGVzdA=="))?;
        assert!(run(frame.clone())?["image"].is_null());
        publish(&s, id, "visible", None)?;
        assert!(run(frame.clone())?["image"].is_string());
        publish(&s, id, "stop", None)?;
        assert!(run(frame).is_err());
        Ok(())
    }
}
