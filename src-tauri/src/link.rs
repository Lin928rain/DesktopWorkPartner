//! Direct, single-peer LAN transport. Only explicit mailbox sends cross the link.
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
pub fn config(s: &Store, mode: &str, input: &str) -> Result<String> {
    let tx = s.db.unchecked_transaction()?;
    if mode == "off" {
        tx.execute(
            "UPDATE messages SET state='cancelled' WHERE state='queued'",
            [],
        )?;
        tx.execute(
            "DELETE FROM config WHERE k GLOB 'peer_*' OR k='remote_agents'",
            [],
        )?;
        tx.commit()?;
        return Ok(String::new());
    }
    ensure!(s.get("peer_mode")?.is_none(), "请先解除当前连接");
    let (addr, key) = match mode {
        "host" => (input, B64.encode(rand::random::<[u8; 32]>())),
        "join" => {
            let (a, k) = input.trim().split_once('#').context("请粘贴完整配对码")?;
            ensure!(B64.decode(k)?.len() == 32, "无效配对码");
            (a, k.to_owned())
        }
        _ => bail!("请选择创建或加入连接"),
    };
    let endpoint: SocketAddr = addr.parse().context("请输入本机局域网 IPv4:端口")?;
    ensure!(
        matches!(endpoint.ip(),std::net::IpAddr::V4(ip) if ip.is_private()||ip.is_loopback())
            && endpoint.port() > 1023,
        "仅支持局域网或本机 IPv4，端口应大于 1023"
    );
    s.put("peer_mode", mode)?;
    s.put("peer_addr", addr)?;
    s.put("peer_secret", &key)?;
    tx.commit()?;
    Ok(format!("{addr}#{key}"))
}
fn still_linked(s: &Store, key: &str) -> Result<bool> {
    Ok(s.get("peer_secret")?.as_deref() == Some(key))
}
fn transmit(s: &Store, c: &mut Channel, key: &str) -> Result<()> {
    ensure!(still_linked(s, key)?, "连接已解除");
    let message = s
        .query("WHERE state='queued' ORDER BY rowid LIMIT 1", [])?
        .pop();
    let packet = Batch {
        device: s.device()?,
        name: s.name(),
        agents: s.agents()?,
        message,
    };
    c.write(&serde_json::to_vec(&packet)?)?;
    if let Some(m) = &packet.message {
        for file in &m.files {
            ensure!(still_linked(s, key)?, "已解除");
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
    Ok(())
}
fn receive(s: &Store, c: &mut Channel, key: &str) -> Result<()> {
    let mut b: Batch = serde_json::from_slice(&c.read(512 * 1024)?)?;
    ensure!(
        b.device != s.device()? && b.device.len() == 32,
        "不能连接本机同一实例"
    );
    ensure!(
        b.agents
            .iter()
            .all(|a| !a.id.contains('/') && a.id != "user"),
        "成员格式无效"
    );
    let mut ack = "ok".to_owned();
    if let Some(m) = &mut b.message {
        ensure!(
            m.kind <= 4 && m.files.len() <= 8 && m.id.len() == 32 && m.text.len() <= 64000,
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
        m.sender = format!("peer/{}", m.sender);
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
    let tx = s.db.unchecked_transaction()?;
    ensure!(still_linked(s, key)?, "连接已解除");
    if let Some(id) = s.get("peer_id")? {
        ensure!(id == b.device, "设备身份已改变，请重新配对")
    }
    if let Some(m) = b.message {
        s.insert(&m)?;
    }
    s.put("peer_id", &b.device)?;
    s.put("peer_name", &b.name)?;
    s.put("remote_agents", &serde_json::to_string(&b.agents)?)?;
    s.put("peer_last", &now().to_string())?;
    s.put("peer_error", "")?;
    tx.commit()?;
    c.write(ack.as_bytes())
}
fn exchange(s: &Store, c: &mut Channel, client: bool, key: &str) -> Result<()> {
    for sending in [client, !client] {
        if sending {
            transmit(s, c, key)?
        } else {
            receive(s, c, key)?
        }
    }
    Ok(())
}
fn run(s: &Store, key: &str) -> Result<()> {
    let client = s.get("peer_mode")?.as_deref() == Some("join");
    let addr: SocketAddr = s.get("peer_addr")?.context("缺少地址")?.parse()?;
    let socket = if client {
        TcpStream::connect_timeout(&addr, Duration::from_secs(3))?
    } else {
        let listener = TcpListener::bind(addr)?;
        listener.set_nonblocking(true)?;
        loop {
            if !still_linked(s, key)? {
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
    while still_linked(s, key)? {
        exchange(s, &mut c, client, key)?;
        if client {
            thread::sleep(Duration::from_millis(1200))
        }
    }
    Ok(())
}
pub fn worker() {
    thread::spawn(|| {
        let Ok(s) = Store::local() else { return };
        loop {
            if let Ok(Some(key)) = s.get("peer_secret") {
                if let Err(e) = run(&s, &key) {
                    if still_linked(&s, &key).unwrap_or(false) {
                        let _ = s.put("peer_error", &e.to_string());
                    }
                    thread::sleep(Duration::from_secs(2));
                }
            } else {
                thread::sleep(Duration::from_millis(700))
            }
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::scratch;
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
                exchange(&b, &mut ch, false, &k)?;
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
            exchange(&a, &mut ch, true, &key)?;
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
