use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use clap::{Parser, Subcommand};
use desktop_work_partner::space;
use desktop_work_partner::store::{Send, Store};
use serde_json::json;
use std::path::PathBuf;
#[derive(Parser)]
#[command(version, about = "WorkPartner · 本机及已配对设备的协作收件箱")]
struct Args {
    #[arg(long = "as", global = true, env = "DWP_AGENT", default_value = "user")]
    actor: String,
    #[arg(long, global = true, env = "DWP_SESSION")]
    session: Option<String>,
    #[command(subcommand)]
    action: Action,
}
#[derive(Subcommand)]
enum Action {
    /// List supported local client adapters and installation hints.
    Clients,
    /// Explicitly inspect the selected client's local sessions.
    Sessions {
        client: String,
    },
    Find {
        query: Option<String>,
        #[arg(long, default_value_t = 12)]
        limit: usize,
    },
    Register {
        id: String,
        #[arg(long)]
        name: String,
        #[arg(long, default_value = "")]
        role: String,
    },
    Devices,
    /// Assign by role. Prefer idle members and exclude the sender.
    Delegate {
        #[arg(long)]
        resume_on_reply: bool,
        #[arg(long)]
        role: String,
        #[arg(long)]
        text: String,
        #[arg(long)]
        attach: Vec<PathBuf>,
    },
    Report {
        id: String,
        #[arg(value_parser=["started","progress","completed","failed"])]
        stage: String,
        #[arg(long, default_value = "")]
        note: String,
    },
    /// Read or change a paired device's explicitly shared directory.
    Remote {
        slot: String,
        #[arg(value_parser=["list","read","get","put","mkdir","watch"])]
        operation: String,
        #[arg(default_value = "")]
        path: String,
        #[arg(long)]
        file: Option<PathBuf>,
        #[arg(long)]
        hash: Option<String>,
    },
    Send {
        #[arg(long)]
        to: String,
        #[arg(long, default_value = "")]
        text: String,
        #[arg(long)]
        attach: Vec<PathBuf>,
    },
    Notify {
        #[arg(long,default_value="message",value_parser=["message","question","file","done","error"])]
        kind: String,
        #[arg(long)]
        text: String,
        #[arg(long)]
        attach: Vec<PathBuf>,
    },
    Reply {
        id: String,
        #[arg(long, default_value = "")]
        text: String,
        #[arg(long)]
        attach: Vec<PathBuf>,
    },
    Inbox {
        #[arg(long)]
        unread: bool,
        #[arg(long, default_value_t = 5)]
        limit: usize,
    },
    Read {
        id: String,
    },
    Status {
        id: String,
    },
    Task {
        title: String,
    },
    Done,
    Save {
        id: String,
        #[arg(long, default_value_t = 1)]
        index: usize,
        #[arg(long)]
        out: PathBuf,
    },
    Info,
}
fn main() -> Result<()> {
    if let Some(home) = dirs::home_dir() {
        if let Some(path) =
            desktop_work_partner::shortcut::forward(&home, &std::env::current_exe()?)?
        {
            let status = std::process::Command::new(path)
                .args(std::env::args_os().skip(1))
                .status()?;
            std::process::exit(status.code().unwrap_or(1))
        }
    }
    let argv = std::env::args().collect::<Vec<_>>();
    if argv.get(1).is_some_and(|s| s == "--completion-hook") {
        let root = desktop_work_partner::clients::channel_root();
        let status = agent_hud_platform::hooks::handle_with_io(
            &argv,
            &root,
            &mut std::io::stdin().lock(),
            &mut std::io::stdout().lock(),
        )
        .unwrap_or(1);
        std::process::exit(status)
    }
    let args = Args::parse();
    let s = Store::local()?;
    let actor = args.actor;
    let session = args.session.or_else(|| {
        if actor == "codex"
            || s.agents().is_ok_and(|list| {
                list.iter()
                    .any(|a| a.id == actor && a.client.as_deref() == Some("codex"))
            })
        {
            std::env::var("CODEX_THREAD_ID").ok()
        } else {
            None
        }
    });
    let kind = match &args.action {
        Action::Notify { kind, .. } => match kind.as_str() {
            "question" => 1,
            "file" => 2,
            "done" => 3,
            "error" => 4,
            _ => 0,
        },
        _ => 0,
    };
    let resume = matches!(
        &args.action,
        Action::Delegate {
            resume_on_reply: true,
            ..
        }
    );
    let post =
        |dest: String, text: String, paths: Vec<PathBuf>, parent: Option<String>| -> Result<_> {
            let m = s.send_with_resume(
                Send {
                    kind,
                    sender: actor.clone(),
                    expected_peer: None,
                    dest,
                    text,
                    session: session.clone(),
                    parent,
                    paths,
                },
                resume,
            )?;
            Ok(json!({"id":m.id,"to":m.dest,"state":m.state,"topic":m.topic}))
        };
    let result = match args.action {
        Action::Devices => json!(s.peers()?),
        Action::Delegate {
            role, text, attach, ..
        } => post(s.delegate(&actor, &role)?, text, attach, None)?,
        Action::Report { id, stage, note } => {
            s.progress(&id, &actor, session.as_deref(), &stage, &note)?;
            s.report(&id)?
        }
        Action::Remote {
            slot,
            operation,
            path,
            file,
            hash,
        } => {
            let ask = |v| space::request(&s, &slot, &actor, v);
            let save = |bytes: Vec<u8>| -> Result<_> {
                let path = file.as_ref().context("请使用 --file 指定一个新文件")?;
                let mut f = std::fs::File::create_new(path)?;
                std::io::Write::write_all(&mut f, &bytes)?;
                Ok(json!({"saved":path,"bytes":bytes.len()}))
            };
            match operation.as_str() {
                "watch" => {
                    ensure!(
                        file.as_ref().is_some_and(|p| !p.exists()),
                        "请用 --file 指定新的 JPEG 文件"
                    );
                    let id = ask(json!({"op":"watch"}))?["id"].clone();
                    let frame = (|| -> Result<_> {
                        loop {
                            let frame = ask(json!({"op":"frame","id":id}))?;
                            if let Some(data) = frame["image"].as_str() {
                                break save(
                                    B64.decode(
                                        data.strip_prefix("data:image/jpeg;base64,")
                                            .context("格式错误")?,
                                    )?,
                                );
                            }
                            std::thread::sleep(std::time::Duration::from_millis(500));
                        }
                    })();
                    let _ = ask(json!({"op":"stop","id":id}));
                    frame?
                }
                "put" => {
                    let f = file.context("请用 --file 指定上传文件")?;
                    ensure!(
                        f.is_file()
                            && f.metadata()?.len() <= desktop_work_partner::store::MAX_BYTES as u64,
                        "文件超过限制"
                    );
                    ask(
                        json!({"op":"write","path":path,"data":B64.encode(std::fs::read(f)?),"hash":hash}),
                    )?
                }
                "read" | "get" => {
                    let v = ask(json!({"op":"read","path":path}))?;
                    let bytes = B64.decode(v["data"].as_str().context("没有内容")?)?;
                    let mut out = if operation == "get" {
                        save(bytes)?
                    } else {
                        json!({"text":String::from_utf8(bytes).context("请用 get 保存二进制文件")?})
                    };
                    out["hash"] = v["hash"].clone();
                    out
                }
                _ => ask(json!({"op":operation,"path":path}))?,
            }
        }
        Action::Clients => desktop_work_partner::clients::catalog(true)?,
        Action::Sessions { client } => desktop_work_partner::clients::sessions(&client)?,
        Action::Find { query, limit } => {
            let q = query.unwrap_or_default().to_lowercase();
            let agents: Vec<_> = s
                .directory()?
                .into_iter()
                .filter(|a| {
                    let hay = format!("{} {} {}", a.id, a.name, a.role).to_lowercase();
                    q.split_whitespace().all(|word| hay.contains(word))
                })
                .take(limit.min(100))
                .collect();
            json!(agents)
        }
        Action::Register { id, name, role } => {
            s.save_agent(&id, &name, &role)?;
            json!({"id":id})
        }
        Action::Send { to, text, attach } => post(to, text, attach, None)?,
        Action::Notify { text, attach, .. } => post("user".into(), text, attach, None)?,
        Action::Reply { id, text, attach } => post(String::new(), text, attach, Some(id))?,
        Action::Inbox { unread, limit } => {
            json!(s.inbox(&actor, session.as_deref(), unread, limit)?)
        }
        Action::Read { id } => {
            s.mark(&id, &actor, session.as_deref())?;
            json!(s.message(&id)?)
        }
        Action::Status { id } => {
            let m = s.message(&id)?;
            json!({"id":m.id,"state":m.state,"report":s.report(&id)?,"seen":m.seen,"to":m.dest})
        }
        Action::Task { title } => {
            s.task(&actor, &title)?;
            json!({"task":title})
        }
        Action::Done => {
            s.task(&actor, "")?;
            json!({"task":null})
        }
        Action::Save { id, index, out } => {
            let m = s.message(&id)?;
            ensure!(
                m.dest == actor
                    && m.target_session
                        .as_ref()
                        .is_none_or(|t| Some(t) == session.as_ref()),
                "收件人或会话不匹配"
            );
            let f = m
                .files
                .get(index.checked_sub(1).context("序号从 1 开始")?)
                .context("找不到附件")?;
            let data = s.read_file(f)?;
            let mut file = std::fs::File::create_new(&out)?;
            std::io::Write::write_all(&mut file, &data)?;
            json!({"saved":out,"size":f.size})
        }
        Action::Info => {
            json!({"device":s.device()?,"name":s.name(),"home":s.root,"peer":s.get("peer_name")?,"as":actor,"session":session})
        }
    };
    println!("{result}");
    Ok(())
}
