use anyhow::{ensure, Context, Result};
use clap::{Parser, Subcommand};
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
        if actor == "codex" {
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
    let post =
        |dest: String, text: String, paths: Vec<PathBuf>, parent: Option<String>| -> Result<_> {
            let m = s.send(Send {
                kind,
                sender: actor.clone(),
                expected_peer: None,
                dest,
                text,
                session: session.clone(),
                parent,
                paths,
            })?;
            Ok(json!({"id":m.id,"to":m.dest,"state":m.state,"topic":m.topic}))
        };
    let result = match args.action {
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
            json!({"id":m.id,"state":m.state,"seen":m.seen,"to":m.dest})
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
