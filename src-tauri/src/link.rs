//! One independently paired channel per device. Version 1 peers only speak mail.
use crate::store::*;
use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use serde::{Deserialize, Serialize};
use snow::{Builder, TransportState};
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    thread,
    time::Duration,
};
const PROTOCOL: &str = "Noise_NNpsk0_25519_ChaChaPoly_BLAKE2s";
const CHUNK: usize = 48000;

#[derive(Serialize, Deserialize)]
struct Batch {
    device: String,
    name: String,
    agents: Vec<Agent>,
    message: Option<Message>,
    #[serde(default)]
    version: u8,
    #[serde(default)]
    reports: Vec<crate::flow::Report>,
    #[serde(default)]
    request: Option<crate::space::Request>,
}
struct Channel {
    tcp: TcpStream,
    noise: TransportState,
}
fn write_frame(socket: &mut TcpStream, data: &[u8]) -> Result<()> {
    socket.write_all(&u16::try_from(data.len())?.to_be_bytes())?;
    socket.write_all(data)?;
    Ok(())
}
fn frame(socket: &mut TcpStream) -> Result<Vec<u8>> {
    let mut size = [0; 2];
    socket.read_exact(&mut size)?;
    let mut bytes = vec![0; u16::from_be_bytes(size) as usize];
    socket.read_exact(&mut bytes)?;
    Ok(bytes)
}
impl Channel {
    fn connect(mut tcp: TcpStream, client: bool, key: &str) -> Result<Self> {
        tcp.set_read_timeout(Some(Duration::from_secs(7)))?;
        tcp.set_write_timeout(Some(Duration::from_secs(7)))?;
        tcp.set_nodelay(true)?;
        let psk = B64.decode(key)?;
        ensure!(psk.len() == 32, "配对码无效");
        let builder = Builder::new(PROTOCOL.parse()?)
            .prologue(b"WorkPartner Mail v1")
            .psk(0, &psk);
        let mut hs = if client {
            builder.build_initiator()?
        } else {
            builder.build_responder()?
        };
        let mut buf = vec![0; 65535];
        for sending in [client, !client] {
            if sending {
                let n = hs.write_message(&[], &mut buf)?;
                write_frame(&mut tcp, &buf[..n])?;
            } else {
                hs.read_message(&frame(&mut tcp)?, &mut buf)?;
            }
        }
        Ok(Self {
            tcp,
            noise: hs.into_transport_mode()?,
        })
    }
    fn write(&mut self, data: &[u8]) -> Result<()> {
        let mut buf = vec![0; 65535];
        for part in
            std::iter::once(&(data.len() as u32).to_be_bytes()[..]).chain(data.chunks(CHUNK))
        {
            let n = self.noise.write_message(part, &mut buf)?;
            write_frame(&mut self.tcp, &buf[..n])?
        }
        Ok(())
    }
    fn read(&mut self, max: usize) -> Result<Vec<u8>> {
        let mut buf = vec![0; 65535];
        let n = self.noise.read_message(&frame(&mut self.tcp)?, &mut buf)?;
        ensure!(n == 4, "消息长度无效");
        let len = u32::from_be_bytes(buf[..4].try_into()?) as usize;
        ensure!(len <= max, "消息超过上限");
        let mut data = Vec::with_capacity(len);
        while data.len() < len {
            let n = self.noise.read_message(&frame(&mut self.tcp)?, &mut buf)?;
            ensure!(n > 0 && data.len() + n <= len, "数据块错误");
            data.extend_from_slice(&buf[..n]);
        }
        Ok(data)
    }
}
impl Store {
    pub fn slots(&self) -> Result<Vec<String>> {
        let mut st = self.db.prepare(
            "SELECT substr(k,1,length(k)-5) FROM config WHERE k GLOB 'peer*_mode' ORDER BY rowid",
        )?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub fn peer(&self, slot: &str, key: &str) -> Result<Option<String>> {
        ensure!(
            slot.strip_prefix("peer")
                .is_some_and(|s| s.bytes().all(|c| c.is_ascii_digit())),
            "设备地址无效"
        );
        self.get(&format!("{slot}_{key}"))
    }
    pub fn online(&self, slot: &str) -> bool {
        self.peer(slot, "last")
            .ok()
            .flatten()
            .and_then(|v| v.parse::<i64>().ok())
            .is_some_and(|t| now() - t < 8000)
    }
    pub fn peers(&self) -> Result<Vec<Value>> {
        self.slots()?.iter().map(|slot|{
       let attr=|k|self.peer(slot,k);
       Ok(json!({"slot":slot,"id":attr("id")?,"name":attr("name")?,"addr":attr("addr")?,"mode":attr("mode")?,"last":attr("last")?.and_then(|s|s.parse::<i64>().ok()),"error":attr("error")?,"share":attr("share")?,"write":attr("write")?.as_deref()==Some("1"),"version":attr("version")?}))
    }).collect()
    }
}
use serde_json::{json, Value};
pub fn config(s: &Store, mode: &str, input: &str) -> Result<String> {
    let tx = s.write_tx()?;
    if mode == "off" {
        let slot = if input.is_empty() { "peer" } else { input };
        ensure!(s.slots()?.iter().any(|x| x == slot), "连接不存在");
        tx.execute(
            "UPDATE messages SET state='cancelled' WHERE state='queued' AND dest GLOB ?",
            [format!("{slot}/*")],
        )?;
        tx.execute("DELETE FROM config WHERE k GLOB ?", [format!("{slot}_*")])?;
        tx.execute("DELETE FROM requests WHERE slot=?", [slot])?;
        tx.execute("UPDATE reports SET sync=NULL WHERE sync=?", [slot])?;
        tx.commit()?;
        crate::space::revoke(Some((s, slot)));
        return Ok(String::new());
    }
    let slots = s.slots()?;
    ensure!(slots.len() < 16, "最多同时连接 16 台设备");
    let slot = if s.get("slot_counter")?.is_none() && slots.is_empty() {
        s.put("slot_counter", "1")?;
        "peer".to_owned()
    } else {
        let n = s
            .get("slot_counter")?
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(1)
            + 1;
        s.put("slot_counter", &n.to_string())?;
        format!("peer{n}")
    };
    let (addr, key) = match mode {
        "host" => (input.trim(), B64.encode(rand::random::<[u8; 32]>())),
        "join" => {
            let (a, k) = input.trim().split_once('#').context("请粘贴完整配对码")?;
            ensure!(B64.decode(k)?.len() == 32, "无效配对码");
            (a, k.to_owned())
        }
        _ => bail!("请选择创建或加入连接"),
    };
    let endpoint: SocketAddr = addr.parse().context("地址格式应为 IPv4:端口")?;
    let SocketAddr::V4(v4) = endpoint else {
        bail!("当前仅支持 IPv4 地址");
    };
    let ip = v4.ip();
    // RFC 6598 shared space used by Tailscale is separate from RFC 1918.
    let shared = matches!(ip.octets(), [100, 64..=127, _, _]);
    ensure!(
        ip.is_private() || ip.is_loopback() || shared,
        "请使用私有 IPv4、虚拟局域网地址（100.64.0.0/10）或本机回环地址"
    );
    ensure!(v4.port() > 1023, "端口范围为 1024 至 65535");
    for p in slots {
        ensure!(
            s.peer(&p, "addr")?.as_deref() != Some(addr)
                && s.peer(&p, "secret")?.as_deref() != Some(&key),
            "连接已存在，请使用不同端口和配对码"
        );
    }
    s.put(&format!("{slot}_mode"), mode)?;
    s.put(&format!("{slot}_addr"), addr)?;
    s.put(&format!("{slot}_secret"), &key)?;
    tx.commit()?;
    Ok(format!("{addr}#{key}"))
}
fn still_linked(s: &Store, slot: &str, key: &str) -> Result<bool> {
    Ok(s.peer(slot, "secret")?.as_deref() == Some(key))
}
fn transmit(s: &Store, c: &mut Channel, slot: &str, key: &str) -> Result<()> {
    ensure!(still_linked(s, slot, key)?, "连接已解除");
    let mut message = s
        .query(
            "WHERE state='queued' AND dest GLOB ? ORDER BY rowid LIMIT 1",
            [format!("{slot}/*")],
        )?
        .pop();
    if let Some(m) = message.as_mut() {
        m.dest = format!("peer/{}", m.dest.split_once('/').unwrap().1);
    }
    let v2 = s.peer(slot, "version")?.as_deref() == Some("2");
    let reports = if v2 { s.pending_reports(slot)? } else { vec![] };
    let request = if v2 {
        crate::space::take(s, slot)?
    } else {
        None
    };
    let packet = Batch {
        device: s.device()?,
        name: s.name(),
        agents: s.list_agents(true)?,
        message,
        version: 2,
        reports,
        request,
    };
    c.write(&serde_json::to_vec(&packet)?)?;
    if let Some(m) = &packet.message {
        for file in &m.files {
            ensure!(still_linked(s, slot, key)?, "已解除");
            c.write(&s.read_file(file)?)?;
        }
        ensure!(c.read(64)? == m.id.as_bytes(), "回执 ID 不匹配");
        s.db.execute(
            "UPDATE messages SET state='delivered' WHERE id=? AND state='queued'",
            [&m.id],
        )?;
    } else {
        ensure!(c.read(64)? == b"ok", "回执无效")
    }
    for r in packet.reports {
        s.ack_report(&r, slot)?;
    }
    if let Some(req) = packet.request {
        let result: Value = serde_json::from_slice(&c.read(crate::space::WIRE)?)?;
        crate::space::finish(s, slot, &req, &result)?;
    }
    Ok(())
}
fn receive(s: &Store, c: &mut Channel, slot: &str, key: &str) -> Result<()> {
    let mut b: Batch = serde_json::from_slice(&c.read(crate::space::WIRE)?)?;
    ensure!(
        b.device != s.device()?
            && b.device.len() == 32
            && b.device.bytes().all(|b| b.is_ascii_hexdigit())
            && b.name.len() < 512
            && b.reports.len() <= 64,
        "不能连接本机同一实例"
    );
    ensure!(
        b.agents.iter().all(|a| valid(&a.id)
            && a.name.len() <= 100
            && a.role.len() < 1024
            && a.task.len() <= 512
            && a.activity.len() < 128
            && a.id != "user"),
        "成员格式无效"
    );
    ensure!(still_linked(s, slot, key)?, "已解除");
    if let Some(id) = s.peer(slot, "id")? {
        ensure!(id == b.device, "设备身份已改变，请重新配对")
    }
    let mut ack = "ok".to_owned();
    if let Some(m) = &mut b.message {
        ensure!(
            m.kind <= 4
                && m.files.len() <= 8
                && m.id.len() == 32
                && m.id.bytes().all(|b| b.is_ascii_hexdigit())
                && m.text.len() <= 64000,
            "消息格式错误"
        );
        let target = m.dest.strip_prefix("peer/").context("无效地址")?;
        ensure!(
            s.known(target)? && (m.sender == "user" || b.agents.iter().any(|a| a.id == m.sender)),
            "找不到收发双方"
        );
        let mut remaining = MAX_BYTES;
        for file in &m.files {
            ensure!(
                file.size <= remaining && !file.name.contains(['/', '\\', ':']),
                "附件格式无效"
            );
            let data = c.read(remaining)?;
            remaining -= data.len();
            ensure!(
                data.len() == file.size
                    && s.store_file(&data, file.name.clone())?.hash == file.hash,
                "附件校验失败"
            );
        }
        m.sender = format!("{slot}/{}", m.sender);
        ensure!(
            m.peer_id.as_ref() == Some(&s.device()?),
            "消息的目标设备与本机不一致"
        );
        m.peer_id = Some(b.device.clone());
        m.dest = target.to_string();
        m.time = now();
        m.seen = false;
        m.state = "stored".into();
        ack = m.id.clone();
    }
    let tx = s.write_tx()?;
    ensure!(still_linked(s, slot, key)?, "连接已解除");
    if s.peer(slot, "id")?.is_none() {
        for other in s.slots()? {
            ensure!(
                other == slot || s.peer(&other, "id")?.as_ref() != Some(&b.device),
                "已连接同一设备"
            )
        }
    }
    if let Some(m) = b.message {
        s.insert(&m)?;
    }
    for report in &b.reports {
        s.accept_report(slot, &b.device, report)?;
    }
    let put = |k: &str, v: &str| s.put(&format!("{slot}_{k}"), v);
    put("id", &b.device)?;
    put("name", &b.name)?;
    put("agents", &serde_json::to_string(&b.agents)?)?;
    put("version", &b.version.to_string())?;
    put("last", &now().to_string())?;
    put("error", "")?;
    tx.commit()?;
    c.write(ack.as_bytes())?;
    if let Some(request) = b.request {
        ensure!(still_linked(s, slot, key)?, "连接已解除");
        let result = crate::space::answer(s, slot, &request);
        c.write(&serde_json::to_vec(&result)?)?;
    }
    Ok(())
}
fn exchange(s: &Store, c: &mut Channel, client: bool, slot: &str, key: &str) -> Result<()> {
    for sending in [client, !client] {
        if sending {
            transmit(s, c, slot, key)?
        } else {
            receive(s, c, slot, key)?
        }
    }
    Ok(())
}
fn run(s: &Store, slot: &str, key: &str) -> Result<()> {
    let client = s.peer(slot, "mode")?.as_deref() == Some("join");
    let addr: SocketAddr = s.peer(slot, "addr")?.context("缺少地址")?.parse()?;
    let socket = if client {
        TcpStream::connect_timeout(&addr, Duration::from_secs(3))?
    } else {
        let listener = TcpListener::bind(addr)?;
        listener.set_nonblocking(true)?;
        loop {
            if !still_linked(s, slot, key)? {
                return Ok(());
            }
            match listener.accept() {
                Ok((socket, _)) => {
                    socket.set_nonblocking(false)?;
                    break socket;
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(350))
                }
                Err(e) => return Err(e.into()),
            }
        }
    };
    let mut c = Channel::connect(socket, client, key)?;
    while still_linked(s, slot, key)? {
        exchange(s, &mut c, client, slot, key)?;
        if client {
            thread::sleep(Duration::from_millis(1200))
        }
    }
    Ok(())
}
pub fn worker() {
    thread::spawn(|| {
        let Ok(s) = Store::local() else { return };
        let mut workers = std::collections::HashMap::<String, thread::JoinHandle<()>>::new();
        loop {
            workers.retain(|_, t| !t.is_finished());
            for slot in s.slots().unwrap_or_default() {
                workers.entry(slot.clone()).or_insert_with(|| {
                    thread::spawn(move || {
                        let Ok(s) = Store::local() else { return };
                        let Ok(Some(key)) = s.peer(&slot, "secret") else {
                            return;
                        };
                        while still_linked(&s, &slot, &key).unwrap_or(false) {
                            if let Err(e) = run(&s, &slot, &key) {
                                crate::space::revoke(Some((&s, &slot)));
                                if still_linked(&s, &slot, &key).unwrap_or(false) {
                                    let _ = s.put(&format!("{slot}_error"), &e.to_string());
                                    let _ = s.put(&format!("{slot}_last"), "0");
                                }
                                thread::sleep(Duration::from_secs(2))
                            }
                        }
                    })
                });
            }
            if let Ok(Some(req)) = crate::space::take(&s, "local") {
                let response = crate::space::answer(&s, "local", &req);
                let _ = crate::space::finish(&s, "local", &req, &response);
            }
            let _ =
                s.db.execute("DELETE FROM requests WHERE expires<?", [now()]);
            thread::sleep(Duration::from_millis(700))
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::scratch;
    #[test]
    fn shared_ipv4_pairing_boundaries() -> Result<()> {
        let root = tempfile::tempdir()?;
        let a = Store::open(&root.path().join("host"))?;
        let b = Store::open(&root.path().join("join"))?;
        for addr in [
            "100.63.255.255:45820",
            "100.128.0.0:45820",
            "100.78.0.10:1023",
            "0.0.0.0:45820",
            "8.8.8.8:45820",
            "[::1]:45820",
        ] {
            assert!(config(&a, "host", addr).is_err());
            assert!(config(&b, "join", &format!("{addr}#{}", B64.encode([1; 32]))).is_err());
        }
        assert!(a.slots()?.is_empty() && b.slots()?.is_empty());
        for addr in [
            "100.64.0.0:1024",
            "100.78.0.10:45820",
            "100.127.255.255:65535",
            "10.0.0.1:45820",
            "172.16.0.1:45820",
            "192.168.1.2:45820",
            "127.0.0.1:45820",
        ] {
            let code = config(&a, "host", addr)?;
            assert_eq!(config(&b, "join", &code)?, code);
        }
        assert_eq!(a.slots()?.len(), 7);
        assert_eq!(b.slots()?.len(), 7);
        Ok(())
    }
    #[test]
    fn two_devices_reconnect_and_reply() -> Result<()> {
        let (a, ra) = scratch()?;
        let (b, rb) = scratch()?;
        a.save_agent("codex", "Codex", "")?;
        b.save_agent("claude", "Claude Code", "")?;
        a.bind_codex("codex", &uuid::Uuid::new_v4().to_string())?;
        b.bind_codex("claude", &uuid::Uuid::new_v4().to_string())?;
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        let code = config(&a, "host", &addr.to_string())?;
        config(&b, "join", &code)?;
        let key = a.get("peer_secret")?.unwrap();
        let file = ra.join("测试.txt");
        std::fs::write(&file, "好".repeat(50000))?;
        let k = key.clone();
        let handle = thread::spawn(move || -> Result<()> {
            for _ in 0..3 {
                let mut ch = Channel::connect(listener.accept()?.0, false, &k)?;
                exchange(&b, &mut ch, false, "peer", &k)?;
                let inbox = b.inbox("claude", None, false, 10)?;
                if let Some(m) = inbox.first() {
                    assert_eq!(inbox.len(), 1);
                    assert_eq!(b.snapshot()?["codex"]["claude"]["status"], "pending");
                    assert_eq!(
                        b.db.query_row("SELECT COUNT(*) FROM codex_jobs", [], |r| r
                            .get::<_, i64>(0))?,
                        1
                    );
                    assert_eq!(b.read_file(&m.files[0])?.len(), 150000);
                    if b.query("WHERE sender='claude'", [])?.is_empty() {
                        b.send(Send {
                            sender: "claude".into(),
                            text: "通过".into(),
                            parent: Some(m.id.clone()),
                            ..Default::default()
                        })?;
                    }
                }
            }
            Ok(())
        });
        for i in 0..3 {
            if i == 1 {
                a.send(Send {
                    sender: "codex".into(),
                    session: Some("A".into()),
                    dest: "peer/claude".into(),
                    text: "请测试".into(),
                    paths: vec![file.clone()],
                    ..Default::default()
                })?;
            }
            if i == 2 {
                a.db.execute(
                    "UPDATE messages SET state='queued' WHERE sender='codex'",
                    [],
                )?;
            }
            let mut ch = Channel::connect(TcpStream::connect(addr)?, true, &key)?;
            exchange(&a, &mut ch, true, "peer", &key)?;
        }
        handle.join().unwrap()?;
        assert!(a.snapshot()?["codex"]["codex"]["status"].is_null());
        assert_eq!(a.inbox("codex", Some("A"), false, 5)?[0].text, "通过");
        assert!(a.inbox("codex", Some("B"), false, 5)?.is_empty());
        let original = a.inbox("codex", Some("A"), false, 5)?.remove(0);
        config(&a, "off", "")?;
        assert!(a
            .send(Send {
                sender: "codex".into(),
                session: Some("A".into()),
                parent: Some(original.id),
                text: "请勿改投".into(),
                ..Default::default()
            })
            .is_err());
        drop(a);
        std::fs::remove_dir_all(ra)?;
        std::fs::remove_dir_all(rb)?;
        Ok(())
    }
    #[test]
    fn wrong_pair_code_rejected() -> Result<()> {
        let socket = TcpListener::bind("127.0.0.1:0")?;
        let addr = socket.local_addr()?;
        let t = thread::spawn(move || {
            Channel::connect(socket.accept().unwrap().0, false, &B64.encode([1; 32])).is_err()
        });
        assert!(Channel::connect(TcpStream::connect(addr)?, true, &B64.encode([2; 32])).is_err());
        assert!(t.join().unwrap());
        Ok(())
    }
}
