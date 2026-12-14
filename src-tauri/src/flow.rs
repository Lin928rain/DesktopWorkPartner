//! Delivery receipts belong to a message, independently of the transport acknowledgement.
use crate::{clients, store::*};
use anyhow::{ensure, Context, Result};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
#[derive(Serialize, Deserialize)]
pub struct Report {
    id: String,
    stage: String,
    note: String,
    changed: i64,
}
fn rank(stage: &str) -> u8 {
    match stage {
        "read" => 1,
        "started" => 2,
        "progress" => 3,
        "completed" | "failed" => 4,
        "replied" => 5,
        _ => 0,
    }
}
impl Store {
    pub fn stage(
        &self,
        id: &str,
        who: &str,
        session: Option<&str>,
        stage: &str,
        note: &str,
    ) -> Result<()> {
        let m = self.message(id)?;
        ensure!(
            m.dest == who
                && !who.contains('/')
                && m.target_session
                    .as_deref()
                    .is_none_or(|s| Some(s) == session),
            "不属于当前收件箱"
        );
        ensure!(
            rank(stage) > 0 && note.len() <= 512,
            "回执无效，说明限 512 字节"
        );
        let previous = self.report(id)?;
        if let Some(old) = previous["stage"].as_str() {
            if stage == "read" || (stage == "replied" && matches!(old, "failed" | "completed")) {
                return Ok(());
            }
            ensure!(
                rank(old) <= rank(stage) && (rank(old) != 4 || stage == "replied" || stage == old),
                "任务状态已更新，不能回退"
            );
        }
        let sync = m.sender.split_once('/').map(|p| p.0);
        let changed = now().max(previous["changed"].as_i64().unwrap_or(0) + 1);
        self.db
            .execute("UPDATE messages SET seen=1 WHERE id=?", [id])?;
        self.db.execute(
            "INSERT OR REPLACE INTO reports VALUES(?,?,?,?,?)",
            params![id, stage, note, changed, sync],
        )?;
        Ok(())
    }
    pub fn progress(
        &self,
        id: &str,
        who: &str,
        session: Option<&str>,
        stage: &str,
        note: &str,
    ) -> Result<()> {
        let tx = self.write_tx()?;
        self.stage(id, who, session, stage, note)?;
        tx.commit()?;
        Ok(())
    }
    pub fn report(&self, id: &str) -> Result<Value> {
        Ok(self.db.query_row("SELECT stage,note,changed FROM reports WHERE message=?",[id],|r|Ok(json!({"stage":r.get::<_,String>(0)?,"note":r.get::<_,String>(1)?,"changed":r.get::<_,i64>(2)?}))).map_or_else(|e|match e{rusqlite::Error::QueryReturnedNoRows=>Ok(Value::Null),_=>Err(e)},Ok)?)
    }
    pub fn reports(&self) -> Result<Value> {
        let mut out = json!({});
        let mut st=self.db.prepare("SELECT message,stage,note,changed FROM reports WHERE message IN (SELECT id FROM messages ORDER BY rowid DESC LIMIT 150)")?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            out[r.get::<_, String>(0)?] = json!({"stage":r.get::<_,String>(1)?,"note":r.get::<_,String>(2)?,"changed":r.get::<_,i64>(3)?});
        }
        Ok(out)
    }
    pub fn pending_reports(&self, slot: &str) -> Result<Vec<Report>> {
        let mut st = self.db.prepare(
            "SELECT message,stage,note,changed FROM reports WHERE sync=? ORDER BY changed LIMIT 64",
        )?;
        let rows = st.query_map([slot], |r| {
            Ok(Report {
                id: r.get(0)?,
                stage: r.get(1)?,
                note: r.get(2)?,
                changed: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub fn ack_report(&self, r: &Report, slot: &str) -> Result<()> {
        self.db.execute(
            "UPDATE reports SET sync=NULL WHERE message=? AND changed=? AND sync=?",
            params![r.id, r.changed, slot],
        )?;
        Ok(())
    }
    pub fn accept_report(&self, slot: &str, device: &str, r: &Report) -> Result<()> {
        if rank(&r.stage) == 0 || r.note.len() > 512 {
            return Ok(());
        }
        let n=self.db.execute("UPDATE messages SET seen=1 WHERE id=? AND dest GLOB ? AND json_extract(body,'$.peer_id')=?",params![r.id,format!("{slot}/*"),device])?;
        if n > 0 {
            self.db.execute("INSERT INTO reports VALUES(?,?,?,?,NULL) ON CONFLICT(message) DO UPDATE SET stage=excluded.stage,note=excluded.note,changed=excluded.changed WHERE reports.changed<excluded.changed",params![r.id,r.stage,r.note,r.changed])?;
        }
        Ok(())
    }
    pub fn delegate(&self, actor: &str, role: &str) -> Result<String> {
        let query = role.trim().to_lowercase();
        ensure!(!query.is_empty(), "请指定特长");
        let mut best = None;
        for a in self.directory()? {
            if a.id == actor
                || a.id
                    .split_once('/')
                    .is_some_and(|(slot, _)| !self.online(slot))
            {
                continue;
            }
            let hay = a.role.to_lowercase();
            if !query.split_whitespace().all(|part| hay.contains(part)) {
                continue;
            }
            let busy = (!a.task.is_empty() && now() - a.updated < 3600000)
                || matches!(a.activity.as_str(), "running" | "waiting");
            let score = (busy, hay != query, a.id);
            if best.as_ref().is_none_or(|b| b > &score) {
                best = Some(score)
            }
        }
        Ok(best
            .context("没有符合特长的在线设备成员，请用 dwp find 检查角色")?
            .2)
    }
    pub fn track(&self, member: &str, client: &str, thread: &str) -> Result<()> {
        let tx = self.write_tx()?;
        ensure!(self.known(member)? && member != "user", "未知本机成员");
        if thread.is_empty() {
            tx.execute("DELETE FROM tracking WHERE member=?", [member])?;
        } else {
            ensure!(
                clients::supported(client) && thread.len() <= 512,
                "未知客户端或无效会话"
            );
            ensure!(
                !tx.prepare("SELECT 1 FROM member_clients WHERE member=? AND client!=?")?
                    .exists([member, client])?,
                "请先关联该客户端"
            );
            tx.execute(
                "INSERT OR REPLACE INTO tracking VALUES(?,?,?,'',0)",
                [member, client, thread],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn tracking(&self) -> Result<Value> {
        let mut result = json!({});
        let mut st = self
            .db
            .prepare("SELECT member,client,thread,activity,checked FROM tracking")?;
        let mut rows = st.query([])?;
        while let Some(row) = rows.next()? {
            result[row.get::<_, String>(0)?] = json!({"client":row.get::<_,String>(1)?,"thread":row.get::<_,String>(2)?,"state":row.get::<_,String>(3)?,"checked":row.get::<_,i64>(4)?});
        }
        Ok(result)
    }
    fn observe(&self, client: &str, list: &Value, targets: &Value) -> Result<()> {
        for (member, config) in targets.as_object().unwrap() {
            if config["client"] != client {
                continue;
            }
            let found = list
                .as_array()
                .and_then(|l| l.iter().find(|t| t["id"] == config["thread"]));
            let activity = match found {
                Some(t) => match t["state"].as_str() {
                    Some("running" | "waiting" | "idle") => t["state"].as_str().unwrap(),
                    _ if t["live"] == true => "connected",
                    _ => "unknown",
                },
                None => "missing",
            };
            self.db.execute(
                "UPDATE tracking SET activity=?,checked=? WHERE member=? AND client=? AND thread=?",
                params![activity, now(), member, client, config["thread"].as_str()],
            )?;
        }
        Ok(())
    }
}
pub fn worker() {
    std::thread::spawn(|| {
        let Ok(s) = Store::local() else { return };
        let mut indexes = std::collections::HashMap::<String, Option<clients::Index>>::new();
        loop {
            if let Ok(targets) = s.tracking() {
                let clients = targets
                    .as_object()
                    .unwrap()
                    .values()
                    .filter_map(|t| t["client"].as_str())
                    .collect::<std::collections::BTreeSet<_>>();
                indexes.retain(|key, _| clients.contains(key.as_str()));
                for client in clients {
                    if !indexes.contains_key(client) {
                        if let Ok(index) = clients::index(client) {
                            indexes.insert(client.to_owned(), index);
                        }
                    }
                    let list = clients::read_index(
                        client,
                        &clients::channel_root(),
                        None,
                        indexes.get_mut(client).and_then(Option::as_mut),
                    )
                    .unwrap_or(Value::Null);
                    let _ = s.observe(client, &list, &targets);
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(15));
        }
    });
}
#[test]
fn continue_once() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let s = Store::open(tmp.path())?;
    let thread = uuid::Uuid::new_v4().to_string();
    s.save_agent("one", "One", "")?;
    s.save_agent("two", "Two", "")?;
    s.bind_codex("one", &thread)?;
    let m = s.send_with_resume(
        Send {
            sender: "one".into(),
            dest: "two".into(),
            text: "check".into(),
            session: Some(thread),
            ..Default::default()
        },
        true,
    )?;
    for _ in 0..2 {
        s.send(Send {
            parent: Some(m.id.clone()),
            sender: "two".into(),
            text: "ok".into(),
            ..Default::default()
        })?;
    }
    assert_eq!(
        s.db.query_row("SELECT COUNT(*) FROM codex_jobs", [], |r| r
            .get::<_, i64>(0))?,
        1
    );
    Ok(())
}
#[test]
fn reports_tracking_and_delegation() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let s = Store::open(tmp.path())?;
    s.save_agent("ui", "前端", "界面 设计")?;
    s.save_agent("ui2", "前端2", "界面 设计")?;
    s.set_client("ui", "claude")?;
    s.track("ui", "claude", "a")?;
    s.observe(
        "claude",
        &json!([{"id":"a","state":"running"},{"id":"b","state":"idle"}]),
        &s.tracking()?,
    )?;
    assert_eq!(s.delegate("user", "设计")?, "ui2");
    assert_eq!(s.agents()?[0].client.as_deref(), Some("claude"));
    let m = s.send(Send {
        sender: "user".into(),
        dest: "ui".into(),
        text: "hi".into(),
        ..Default::default()
    })?;
    assert!(s.progress(&m.id, "ui2", None, "started", "").is_err());
    for stage in ["started", "progress", "completed"] {
        s.progress(&m.id, "ui", None, stage, "ok")?;
    }
    assert!(s.progress(&m.id, "ui", None, "started", "").is_err());
    s.mark(&m.id, "ui", None)?;
    assert_eq!(s.report(&m.id)?["stage"], "completed");
    Ok(())
}
