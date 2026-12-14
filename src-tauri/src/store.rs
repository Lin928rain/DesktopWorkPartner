use anyhow::{bail, ensure, Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

pub const MAX_BYTES: usize = 16 * 1024 * 1024;
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
fn uid() -> String {
    Uuid::new_v4().simple().to_string()
}
pub fn root_dir() -> PathBuf {
    std::env::var_os("DWP_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            dirs::data_local_dir()
                .expect("local data")
                .join("WorkPartner")
        })
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Agent {
    #[serde(default)]
    pub client: Option<String>,
    #[serde(default)]
    pub activity: String,
    pub id: String,
    pub name: String,
    pub role: String,
    pub task: String,
    pub updated: i64,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Attachment {
    pub name: String,
    pub hash: String,
    pub size: usize,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Message {
    #[serde(default)]
    pub kind: u8,
    #[serde(default)]
    pub peer_id: Option<String>,
    pub id: String,
    pub sender: String,
    pub dest: String,
    pub text: String,
    pub time: i64,
    pub files: Vec<Attachment>,
    pub source_session: Option<String>,
    pub target_session: Option<String>,
    pub parent: Option<String>,
    pub topic: String,
    pub state: String,
    pub seen: bool,
}
#[derive(Default, Deserialize, Debug)]
#[serde(default)]
pub struct Send {
    pub kind: u8,
    pub expected_peer: Option<String>,
    pub sender: String,
    pub dest: String,
    pub text: String,
    pub session: Option<String>,
    pub parent: Option<String>,
    pub paths: Vec<PathBuf>,
}
pub struct Store {
    pub db: Connection,
    pub root: PathBuf,
}
pub(crate) fn valid(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
}

impl Store {
    pub fn open(root: &Path) -> Result<Self> {
        fs::create_dir_all(root.join("files"))?;
        let db = Connection::open(root.join("workpartner.sqlite"))?;
        db.busy_timeout(std::time::Duration::from_secs(4))?;
        db.execute_batch("PRAGMA journal_mode=WAL;
  CREATE TABLE IF NOT EXISTS config(k TEXT PRIMARY KEY,v TEXT NOT NULL);
  CREATE TABLE IF NOT EXISTS agents(id TEXT PRIMARY KEY,name TEXT NOT NULL,role TEXT NOT NULL,task TEXT NOT NULL DEFAULT '',updated INTEGER NOT NULL DEFAULT 0);
  CREATE TABLE IF NOT EXISTS unused_presets(id TEXT PRIMARY KEY);
  CREATE VIEW IF NOT EXISTS active_agents AS SELECT * FROM agents WHERE id NOT IN (SELECT id FROM unused_presets);
  CREATE TABLE IF NOT EXISTS messages(id TEXT PRIMARY KEY, sender TEXT,dest TEXT,body TEXT,state TEXT,seen INTEGER DEFAULT 0);
  CREATE TABLE IF NOT EXISTS continuations(parent TEXT PRIMARY KEY,thread TEXT);
  CREATE TABLE IF NOT EXISTS reports(message TEXT PRIMARY KEY,stage TEXT NOT NULL,note TEXT NOT NULL,changed INTEGER NOT NULL,sync TEXT);
  CREATE INDEX IF NOT EXISTS reports_activity ON reports(stage,changed);
  CREATE TABLE IF NOT EXISTS tracking(member TEXT PRIMARY KEY, client TEXT, thread TEXT, activity TEXT,checked INTEGER);
  CREATE TABLE IF NOT EXISTS requests(id TEXT PRIMARY KEY, slot TEXT,device TEXT,body TEXT,expires INTEGER,answer TEXT);
  CREATE TABLE IF NOT EXISTS member_clients(member TEXT PRIMARY KEY,client TEXT NOT NULL);
  CREATE TABLE IF NOT EXISTS codex_bindings(member TEXT PRIMARY KEY,thread TEXT NOT NULL UNIQUE);
  CREATE TABLE IF NOT EXISTS codex_jobs(message TEXT PRIMARY KEY,member TEXT NOT NULL,thread TEXT NOT NULL,status TEXT NOT NULL);
  CREATE INDEX IF NOT EXISTS jobs_status ON codex_jobs(status);
  CREATE INDEX IF NOT EXISTS jobs_member ON codex_jobs(member,thread);
  CREATE INDEX IF NOT EXISTS inbox ON messages(dest,seen);
  CREATE INDEX IF NOT EXISTS queued ON messages(state);")?;
        db.execute("INSERT OR IGNORE INTO config VALUES('device',?1)", [uid()])?;
        db.execute("INSERT OR IGNORE INTO config SELECT 'peer_agents',v FROM config WHERE k='remote_agents'",[])?;
        db.execute("DELETE FROM config WHERE k='remote_agents'", [])?;
        // Older versions created these rows on every open. Hide only untouched
        // examples, preserving their rows and all history for manual reactivation.
        let tx = db.unchecked_transaction()?;
        if tx.execute(
            "INSERT OR IGNORE INTO config VALUES('manual_members','1')",
            [],
        )? == 1
        {
            for (id, name, role, dir) in [
                ("codex", "Codex", "后端 · 工程排查", ".agents/skills"),
                ("claude", "Claude Code", "前端 · 动效设计", ".claude/skills"),
                (
                    "agy",
                    "Antigravity",
                    "调研 · 创意构思",
                    ".gemini/config/skills",
                ),
            ] {
                if root == root_dir()
                    && dirs::home_dir()
                        .is_some_and(|h| h.join(dir).join("workpartner/SKILL.md").is_file())
                {
                    continue;
                }
                tx.execute(
                    "INSERT OR IGNORE INTO unused_presets SELECT id FROM agents
                     WHERE id=?1 AND name=?2 AND role=?3 AND task='' AND updated=0
                     AND NOT EXISTS(SELECT 1 FROM messages WHERE sender=?1 OR dest=?1)
                     AND NOT EXISTS(SELECT 1 FROM config WHERE k='prefs' AND
                        (json_type(v, '$.eyes-' || ?1) IS NOT NULL OR json_type(v, '$.features-' || ?1) IS NOT NULL))",
                    params![id,name,role],
                )?;
            }
        }
        tx.commit()?;
        Ok(Self {
            db,
            root: root.to_owned(),
        })
    }
    pub(crate) fn write_tx(&self) -> Result<rusqlite::Transaction<'_>> {
        Ok(rusqlite::Transaction::new_unchecked(
            &self.db,
            rusqlite::TransactionBehavior::Immediate,
        )?)
    }
    pub fn local() -> Result<Self> {
        Self::open(&root_dir())
    }
    pub fn get(&self, k: &str) -> Result<Option<String>> {
        Ok(self
            .db
            .query_row("SELECT v FROM config WHERE k=?", [k], |r| r.get(0))
            .optional()?)
    }
    pub fn put(&self, k: &str, v: &str) -> Result<()> {
        self.db.execute("INSERT INTO config VALUES(?,?) ON CONFLICT(k) DO UPDATE SET v=excluded.v WHERE v!=excluded.v",[k,v])?;
        Ok(())
    }
    pub fn device(&self) -> Result<String> {
        self.get("device")?.context("缺少设备标识")
    }
    pub fn name(&self) -> String {
        std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or("本机".into())
    }
    pub fn agents(&self) -> Result<Vec<Agent>> {
        self.list_agents(false)
    }
    pub(crate) fn list_agents(&self, broadcast: bool) -> Result<Vec<Agent>> {
        let mut st = self
            .db
            .prepare("SELECT id,name,role,
              CASE WHEN updated>?1 AND task!='' THEN task ELSE COALESCE((SELECT CASE WHEN ?3 OR note='' THEN '正在处理委托' ELSE note END FROM reports JOIN messages m ON m.id=message WHERE dest=agents.id AND stage IN ('started','progress') AND changed>?1 ORDER BY changed DESC LIMIT 1),'') END,
              MAX(updated,coalesce((SELECT max(changed) FROM reports JOIN messages m ON m.id=message WHERE dest=agents.id AND stage IN ('started','progress') AND changed>?1),0)),(SELECT client FROM member_clients WHERE member=id),(SELECT activity FROM tracking WHERE member=id AND checked>?2) FROM agents WHERE id IN (SELECT id FROM active_agents) ORDER BY rowid")?;
        let rows = st.query_map(params![now() - 3600000, now() - 75000, broadcast], |r| {
            Ok(Agent {
                client: r.get(5)?,
                activity: r.get::<_, Option<String>>(6)?.unwrap_or_default(),
                id: r.get(0)?,
                name: r.get(1)?,
                role: r.get(2)?,
                task: r.get(3)?,
                updated: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub fn directory(&self) -> Result<Vec<Agent>> {
        let mut all = self.agents()?;
        for slot in self.slots()? {
            if let Some(s) = self.get(&format!("{slot}_agents"))? {
                let remote: Vec<Agent> = serde_json::from_str(&s)?;
                all.extend(remote.into_iter().map(|mut a| {
                    a.id = format!("{slot}/{}", a.id);
                    a
                }))
            }
        }
        Ok(all)
    }
    pub fn save_agent(&self, id: &str, name: &str, role: &str) -> Result<()> {
        ensure!(
            valid(id) && id != "user",
            "成员 ID 请用英文、数字、点、下划线或连字符，user 为保留名称"
        );
        ensure!(
            !name.trim().is_empty() && name.len() <= 100 && role.len() < 1024,
            "请填写有效名称与简介"
        );
        let tx = self.write_tx()?;
        tx.execute("INSERT INTO agents(id,name,role) VALUES(?,?,?) ON CONFLICT(id) DO UPDATE SET name=excluded.name,role=excluded.role",params![id,name.trim(),role])?;
        tx.execute("DELETE FROM unused_presets WHERE id=?", [id])?;
        tx.commit()?;
        Ok(())
    }
    pub fn task(&self, id: &str, text: &str) -> Result<()> {
        ensure!(text.len() <= 512, "任务标题太长");
        ensure!(
            self.db.execute(
                "UPDATE agents SET task=?,updated=? WHERE id=? AND id NOT IN (SELECT id FROM unused_presets)",
                params![text, now(), id]
            )? == 1,
            "未知的本机成员"
        );
        Ok(())
    }
    pub fn known(&self, id: &str) -> Result<bool> {
        Ok(id == "user"
            || self
                .db
                .prepare("SELECT 1 FROM active_agents WHERE id=?")?
                .exists([id])?)
    }
    pub fn object(&self, hash: &str) -> Result<PathBuf> {
        ensure!(
            hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
            "附件标识无效"
        );
        Ok(self.root.join("files").join(hash))
    }
    pub fn store_file(&self, data: &[u8], name: String) -> Result<Attachment> {
        ensure!(data.len() <= MAX_BYTES, "附件过大");
        let hash = format!("{:x}", Sha256::digest(data));
        let path = self.object(&hash)?;
        if !path.exists() {
            let tmp = self.root.join("files").join(uid());
            fs::write(&tmp, data)?;
            if let Err(e) = fs::rename(&tmp, &path) {
                let _ = fs::remove_file(tmp);
                if !path.exists() {
                    return Err(e.into());
                }
            }
        }
        Ok(Attachment {
            name,
            hash,
            size: data.len(),
        })
    }
    pub fn read_file(&self, f: &Attachment) -> Result<Vec<u8>> {
        let bytes = fs::read(self.object(&f.hash)?)?;
        ensure!(
            bytes.len() == f.size && format!("{:x}", Sha256::digest(&bytes)) == f.hash,
            "附件校验失败"
        );
        Ok(bytes)
    }
    pub fn send(&self, s: Send) -> Result<Message> {
        self.send_with_resume(s, false)
    }
    pub fn send_with_resume(&self, s: Send, resume: bool) -> Result<Message> {
        ensure!(s.kind <= 4, "提醒类型无效");
        ensure!(
            s.session
                .as_ref()
                .is_none_or(|x| !x.is_empty() && x.len() <= 256),
            "会话 ID 长度无效"
        );
        ensure!(
            self.known(&s.sender)?,
            "找不到本机发件人 {}，请先在「成员与互动」添加或用 dwp register 注册",
            s.sender
        );
        ensure!(
            s.text.len() <= 64000 && (!s.text.trim().is_empty() || !s.paths.is_empty()),
            "消息不能为空，最多 64000 字节"
        );
        ensure!(s.paths.len() <= 8, "单次最多 8 份附件");
        let id = uid();
        let mut topic = id.clone();
        let mut target = None;
        let mut dest = s.dest;
        let mut original_peer = None;
        if let Some(parent) = &s.parent {
            let original = self.message(parent)?;
            original_peer = original.peer_id;
            ensure!(original.dest == s.sender, "只能回复发给本成员的消息");
            if let Some(bound) = &original.target_session {
                ensure!(Some(bound) == s.session.as_ref(), "原消息绑定了其他会话")
            }
            dest = original.sender;
            topic = original.topic;
            target = original.source_session;
        }
        let remote = dest.contains('/');
        let slot = dest.split('/').next().unwrap_or_default().to_owned();
        let peer_id = if remote {
            self.peer(&slot, "id")?
        } else {
            None
        };
        ensure!(
            original_peer.is_none() || original_peer == peer_id,
            "原设备已解除配对，不能改投新设备"
        );
        if remote {
            ensure!(
                s.expected_peer.is_none() || s.expected_peer == peer_id,
                "收件设备已变更，请重新选择"
            );
            ensure!(peer_id.is_some(), "设备尚未连接");
            ensure!(
                dest == format!("{slot}/user") || self.directory()?.iter().any(|a| a.id == dest),
                "对端没有此成员"
            );
        } else {
            ensure!(self.known(&dest)?, "未知收件人 {}", dest)
        }
        ensure!(dest != s.sender, "请选择其他收件人");
        let mut total = 0;
        let mut files = vec![];
        for path in s.paths {
            let meta = path
                .metadata()
                .with_context(|| format!("无法读取 {}", path.display()))?;
            ensure!(
                meta.is_file() && meta.len() <= MAX_BYTES as u64,
                "请选择文件，附件合计不超过 16 MiB"
            );
            let bytes = fs::read(&path)?;
            total += bytes.len();
            ensure!(total <= MAX_BYTES, "附件合计不超过 16 MiB");
            files.push(
                self.store_file(
                    &bytes,
                    path.file_name()
                        .context("无文件名")?
                        .to_string_lossy()
                        .to_string(),
                )?,
            )
        }
        let tx = self.write_tx()?;
        ensure!(
            !remote || self.peer(&slot, "id")? == peer_id,
            "收件设备已变更"
        );
        let m = Message {
            kind: if !files.is_empty() && s.kind == 0 {
                2
            } else {
                s.kind
            },
            peer_id: if remote { peer_id } else { None },
            id,
            sender: s.sender,
            dest,
            text: s.text,
            time: now(),
            files,
            source_session: s.session,
            target_session: target,
            parent: s.parent,
            topic,
            state: if remote { "queued" } else { "stored" }.into(),
            seen: false,
        };
        self.insert(&m)?;
        if resume {
            let thread = m
                .source_session
                .as_deref()
                .context("继续一次需要指定原会话")?;
            ensure!(
                m.parent.is_none()
                    && m.sender != "user"
                    && m.dest != "user"
                    && !m.dest.ends_with("/user"),
                "只能用于成员之间的首次委托"
            );
            ensure!(tx.execute("INSERT INTO continuations SELECT ?1,thread FROM codex_bindings WHERE member=?2 AND (thread=?3 OR substr(thread,instr(thread,'/')+1)=?3)",params![m.id,m.sender,thread])?==1,"请先绑定准确的原厂会话");
        }
        if let Some(parent) = &m.parent {
            self.stage(
                parent,
                &m.sender,
                m.source_session.as_deref(),
                "replied",
                "",
            )?;
        }
        tx.commit()?;
        Ok(m)
    }
    pub fn insert(&self, m: &Message) -> Result<bool> {
        let inserted = self.db.execute(
            "INSERT OR IGNORE INTO messages(id,sender,dest,body,state) VALUES(?,?,?,?,?)",
            params![m.id, m.sender, m.dest, serde_json::to_string(m)?, m.state],
        )? == 1;
        // The message and job share the sender or LAN receiver's transaction.
        // One continuation per explicit request, matched against our own outbound
        // envelope. Never use a peer-supplied thread or topic as proof of origin.
        if inserted && m.state == "stored" {
            if let (Some(parent), Some(target)) = (&m.parent, &m.target_session) {
                if let Ok(original) = self.message(parent) {
                    if original.sender == m.dest
                        && original.dest == m.sender
                        && original.source_session.as_ref() == Some(target)
                        && original.topic == m.topic
                        && original.peer_id == m.peer_id
                    {
                        let human = m.sender == "user" || m.sender.ends_with("/user");
                        if human||self.db.execute("DELETE FROM continuations WHERE parent=?1 AND thread IN (SELECT thread FROM codex_bindings WHERE member=?2)",params![parent,m.dest])?==1{
                            self.db.execute("INSERT OR IGNORE INTO codex_jobs SELECT ?1,member,thread,'pending' FROM codex_bindings WHERE member=?2 AND (thread=?3 OR substr(thread,instr(thread,'/')+1)=?3)",params![m.id,m.dest,target])?;
                        }
                    }
                }
            }
        }
        if inserted && m.parent.is_none() && m.state == "stored" && m.target_session.is_none() {
            self.db.execute("INSERT OR IGNORE INTO codex_jobs SELECT ?1,member,thread,'pending' FROM codex_bindings WHERE member=?2",params![m.id,m.dest])?;
        }
        Ok(inserted)
    }
    pub fn set_client(&self, member: &str, id: &str) -> Result<()> {
        ensure!(
            member != "user" && valid(member) && self.known(member)?,
            "请选择本机成员"
        );
        ensure!(id.is_empty() || crate::clients::supported(id), "未知客户端");
        let tx = self.write_tx()?;
        ensure!(
            !tx.prepare("SELECT 1 FROM codex_bindings WHERE member=?")?
                .exists([member])?,
            "请先解除原会话绑定"
        );
        tx.execute("DELETE FROM tracking WHERE member=?", [member])?;
        tx.execute(
            "INSERT OR REPLACE INTO member_clients VALUES(?,?)",
            [member, id],
        )?;
        tx.commit()?;
        Ok(())
    }
    fn client_profiles(&self) -> Result<Value> {
        let mut result = json!({});
        let mut st = self
            .db
            .prepare("SELECT member,client FROM member_clients")?;
        let mut rows = st.query([])?;
        while let Some(row) = rows.next()? {
            result[row.get::<_, String>(0)?] = json!(row.get::<_, String>(1)?);
        }
        Ok(result)
    }
    pub fn codex_wake(&self, member: &str, thread: &str, enabled: bool) -> Result<()> {
        crate::clients::destination("codex", thread)?;
        let tx = self.write_tx()?;
        ensure!(
            tx.prepare("SELECT 1 FROM codex_bindings WHERE member=? AND thread=?")?
                .exists([member, thread])?,
            "会话已变更，请重新选择"
        );
        self.put(&format!("wake:{member}"), if enabled { thread } else { "" })?;
        tx.commit()?;
        Ok(())
    }
    pub fn bind_codex(&self, member: &str, thread: &str) -> Result<()> {
        self.bind_session(member, "codex", thread)
    }
    pub fn bind_session(&self, member: &str, client: &str, thread: &str) -> Result<()> {
        ensure!(
            member != "user" && valid(member) && self.known(member)?,
            "请选择本机成员"
        );
        let tx = self.write_tx()?;
        if thread.is_empty() {
            tx.execute("DELETE FROM tracking WHERE member=?", [member])?;
            tx.execute("DELETE FROM continuations WHERE thread IN (SELECT thread FROM codex_bindings WHERE member=?)",[member])?;
            tx.execute("DELETE FROM codex_bindings WHERE member=?", [member])?;
            tx.execute("DELETE FROM config WHERE k=?", [format!("wake:{member}")])?;
            tx.execute(
                "UPDATE codex_jobs SET status='cancelled' WHERE member=? AND status='pending'",
                [member],
            )?;
        } else {
            let thread = crate::clients::destination(client, thread)?;
            if let Some(key) = crate::clients::mailbox(&thread) {
                let mut aliases = tx.prepare("SELECT thread FROM codex_bindings")?;
                for alias in aliases.query_map([], |r| r.get::<_, String>(0))? {
                    ensure!(
                        crate::clients::mailbox(&alias?).as_ref() != Some(&key),
                        "该会话的回调通道已绑定其他成员"
                    );
                }
            }
            if let Some(expected) = tx
                .query_row(
                    "SELECT client FROM member_clients WHERE member=?",
                    [member],
                    |r| r.get::<_, String>(0),
                )
                .optional()?
            {
                ensure!(expected == client, "客户端已变更，请刷新");
            }
            ensure!(
                tx.execute(
                    "INSERT OR IGNORE INTO codex_bindings VALUES(?,?)",
                    [member, thread.as_str()]
                )? == 1,
                "成员或会话已绑定，请先解除原绑定"
            );
        }
        tx.commit()?;
        Ok(())
    }
    fn codex_bindings(&self) -> Result<Value> {
        let mut bindings = json!({});
        let mut st=self.db.prepare("SELECT member,thread,(SELECT status FROM codex_jobs j WHERE j.member=b.member AND j.thread=b.thread AND status!='cancelled' ORDER BY j.rowid DESC LIMIT 1) FROM codex_bindings b")?;
        let mut rows = st.query([])?;
        while let Some(row) = rows.next()? {
            let target = row.get::<_, String>(1)?;
            let (client, thread) = crate::clients::split(&target);
            let member: String = row.get(0)?;
            let wake = client == "codex"
                && self.get(&format!("wake:{member}"))?.as_deref() == Some(thread);
            bindings[member] = json!({"client":client,"thread":thread,"wake":wake,"status":row.get::<_,Option<String>>(2)?});
        }
        Ok(bindings)
    }
    pub fn query(&self, sql: &str, args: impl rusqlite::Params) -> Result<Vec<Message>> {
        let mut st = self
            .db
            .prepare(&format!("SELECT body,state,seen FROM messages {sql}"))?;
        let mut rows = st.query(args)?;
        let mut all = vec![];
        while let Some(r) = rows.next()? {
            let mut m: Message = serde_json::from_str(r.get_ref(0)?.as_str()?)?;
            m.state = r.get(1)?;
            m.seen = r.get(2)?;
            all.push(m)
        }
        Ok(all)
    }
    pub fn message(&self, id: &str) -> Result<Message> {
        self.query("WHERE id=?", [id])?.pop().context("找不到消息")
    }
    pub fn inbox(
        &self,
        id: &str,
        session: Option<&str>,
        unread: bool,
        limit: usize,
    ) -> Result<Vec<Message>> {
        ensure!(self.known(id)?, "未知收件人");
        self.query("WHERE dest=? AND (?=0 OR seen=0) AND (json_extract(body,'$.target_session') IS NULL OR json_extract(body,'$.target_session')=?) ORDER BY rowid DESC LIMIT ?",params![id,unread,session,limit.min(100) as i64])
    }
    pub fn mark(&self, id: &str, who: &str, session: Option<&str>) -> Result<()> {
        let tx = self.write_tx()?;
        self.stage(id, who, session, "read", "")?;
        tx.commit()?;
        Ok(())
    }
    pub fn snapshot(&self) -> Result<Value> {
        let prefs: Value =
            serde_json::from_str(&self.get("prefs")?.unwrap_or_else(|| "{}".into()))?;
        Ok(
            json!({"access":crate::access::snapshot(self)?,"peers":self.peers()?,"reports":self.reports()?,"tracking":self.tracking()?,"screen":crate::space::screen_status(self)?,"profiles":self.client_profiles()?,"codex":self.codex_bindings()?,"agents":self.directory()?,"name":self.name(),"device":self.device()?,"prefs":prefs,
   "messages":self.query("ORDER BY rowid DESC LIMIT 150",[])?,
   "inbox":self.inbox("user",None,false,30)?,
   "peer":self.get("peer_name")?,"peer_id":self.get("peer_id")?,"last":self.get("peer_last")?.and_then(|s|s.parse::<i64>().ok()),
   "link":self.get("peer_mode")?,"addr":self.get("peer_addr")?,"error":self.get("peer_error")?,
   "queued":self.db.query_row("SELECT COUNT(*) FROM messages WHERE state='queued'",[],|r|r.get::<_,i64>(0))?}),
        )
    }
    pub fn set_pref(&self, k: &str, value: Value) -> Result<()> {
        if !valid(k)
            && !k.strip_prefix("features-").is_some_and(valid)
            && !k.strip_prefix("features-").is_some_and(|v| {
                v.split_once('/')
                    .is_some_and(|(slot, id)| valid(slot) && valid(id))
            })
        {
            bail!("设置名无效")
        }
        let tx = self.write_tx()?;
        let mut prefs: Value =
            serde_json::from_str(&self.get("prefs")?.unwrap_or_else(|| "{}".into()))?;
        prefs[k] = value;
        self.put("prefs", &prefs.to_string())?;
        tx.commit()?;
        Ok(())
    }
}
