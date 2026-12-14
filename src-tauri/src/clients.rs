//! Explicitly scoped, local-only client discovery. No account or quota readers.
use agent_hud_core::{AgentHudCore, SourceRoot};
use agent_hud_platform::{
    claude_plugin::ClaudeChannel,
    deepseek_plugin::DeepSeekChannel,
    delivery::{hook_session_key, Provider},
    NativePlatform,
};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    time::SystemTime,
};

pub fn supported(id: &str) -> bool {
    agent_hud_agents::by_id(id).is_some() && !matches!(id, "glm" | "ark" | "minimax")
}
pub fn skill(id: &str) -> Option<&'static str> {
    Some(match id {
        "codex" => ".agents/skills",
        "claude" => ".claude/skills",
        "antigravity" => ".gemini/config/skills",
        "deepseek" => ".dsh/skills",
        "openclaw" => ".openclaw/skills",
        "hermes" => ".hermes/skills",
        "opencode" => ".config/opencode/skills",
        "copilot" => ".copilot/skills",
        "cursor" => ".cursor/skills",
        "kimi" => ".kimi/skills",
        "pi" => ".pi/agent/skills",
        "qwen" => ".qwen/skills",
        "zcode" => ".zcode/skills",
        "workbuddy" => ".workbuddy/skills",
        "qoder" => ".qoder/skills",
        "trae" => ".trae/skills",
        "trae-cn" => ".trae-cn/skills",
        _ => return None,
    })
}
pub fn route(id: &str) -> &'static str {
    match id {
        "codex" => "codex",
        "claude" | "deepseek" => "plugin",
        "opencode" | "pi" => "observer",
        "cursor" | "trae" | "trae-cn" | "workbuddy" | "qoder" | "qoder-cn" | "qoder-work"
        | "zcode" | "kimi" => "hook",
        _ => "inbox",
    }
}
pub fn catalog(detect: bool) -> Result<Value> {
    let found = if detect && std::env::var_os("DWP_HOME").is_none() {
        NativePlatform::new()
            .map_err(anyhow::Error::msg)?
            .discover_providers()
    } else {
        vec![]
    };
    Ok(Value::Array(agent_hud_agents::ALL.iter().filter(|a|supported(a.id)).map(|a|{
        let id=a.id;
        let label=match id{"deepseek"=>"DeepSeek Harness","hermes"=>"Hermes Agent","copilot"=>"GitHub Copilot CLI",_=>a.name};
        let member=match id{"antigravity"=>"agy","deepseek"=>"dsh",_=>id};
        let detected=found.iter().any(|d|d.id==id && (d.installed||d.configured||d.usage));
        json!({"id":id,"name":label,"member":member,"route":route(id),"detected":detected,"skill":skill(id),"program":a.program,"history":a.sessions.is_some(),"auto":route(id)!="hook"||agent_hud_platform::hooks::launches_here(id)})
    }).collect()))
}
// Preserve v0.3 Codex UUIDs. All other destinations carry their provider.
pub fn destination(client: &str, id: &str) -> Result<String> {
    ensure!(
        !id.is_empty()
            && id.len() <= 180
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-:".contains(&b)),
        "会话 ID 无效"
    );
    match route(client) {
        "codex" => {
            ensure!(
                uuid::Uuid::parse_str(id)?.to_string() == id,
                "无效的会话 ID"
            );
            return Ok(id.into());
        }
        "plugin" if client == "claude" => {
            uuid::Uuid::parse_str(id)?;
        }
        "plugin" => {
            ensure!(
                agent_hud_platform::claude_plugin::valid_name(id),
                "请选择 Harness 的会话 ID"
            )
        }
        "observer" | "hook" => {
            ensure!(
                hook_session_key(Provider::parse(client).context("不支持的客户端")?, id).is_some(),
                "无法识别该会话 ID"
            );
        }
        _ => anyhow::bail!("该客户端仅支持收件箱"),
    }
    Ok(format!("{client}/{id}"))
}
// Several editions use a shared hook mailbox. Never silently alias two bindings.
pub fn mailbox(target: &str) -> Option<String> {
    let (client, thread) = split(target);
    hook_session_key(Provider::parse(client)?, thread)
}
pub fn split(target: &str) -> (&str, &str) {
    target.split_once('/').unwrap_or(("codex", target))
}
pub fn channel_root() -> PathBuf {
    crate::store::root_dir().join("native")
}
pub fn live(root: &Path, client: &str) -> HashSet<String> {
    match client {
        "claude" => ClaudeChannel::new(root.join("claude-channel")).loaded(SystemTime::now()),
        "deepseek" => DeepSeekChannel::new(root.join("deepseek-channel")).loaded(SystemTime::now()),
        _ => HashSet::new(),
    }
}
pub fn sessions(client: &str) -> Result<Value> {
    inspect(client, None)
}
pub fn inspect(client: &str, selected: Option<&str>) -> Result<Value> {
    let mut core = index(client)?;
    read_index(client, &channel_root(), selected, core.as_mut())
}
pub(crate) struct Index {
    core: AgentHudCore,
    // Dropped after the database connection.
    _temp: tempfile::TempDir,
}
pub(crate) fn index(client: &str) -> Result<Option<Index>> {
    ensure!(supported(client), "未知客户端");
    let mut roots = vec![];
    let mut places = vec![];
    let mut bases = vec![];
    if std::env::var_os("DWP_HOME").is_none() {
        let host = NativePlatform::new().map_err(anyhow::Error::msg)?;
        roots = host
            .source_roots()
            .into_iter()
            .filter(|r| r.provider == client)
            .collect();
        places = host
            .own_list_places()
            .into_iter()
            .filter(|p| p.1 == client)
            .collect();
        if client == "claude" {
            bases = host.claude_desktop_bases()
        }
    }
    create_index(roots, places, bases)
}
fn create_index(
    roots: Vec<SourceRoot>,
    places: Vec<(PathBuf, &'static str)>,
    bases: Vec<PathBuf>,
) -> Result<Option<Index>> {
    if roots.is_empty() && places.is_empty() && bases.is_empty() {
        return Ok(None);
    }
    let temp = tempfile::tempdir()?;
    let mut core = AgentHudCore::new(roots, temp.path().to_owned());
    core.set_platform("windows");
    core.set_own_list_places(places);
    core.set_claude_desktop_bases(bases);
    Ok(Some(Index { core, _temp: temp }))
}
pub(crate) fn read_index(
    client: &str,
    data: &Path,
    selected: Option<&str>,
    index: Option<&mut Index>,
) -> Result<Value> {
    let mut loaded = live(data, client);
    let mut rows = Vec::new();
    if let Some(index) = index {
        let core = &mut index.core;
        core.request("snapshot", json!({}))
            .map_err(anyhow::Error::msg)?;
        let list = core
            .request(
                "sessions",
                json!({"source":client,"scope":"all","limit":200}),
            )
            .map_err(anyhow::Error::msg)?;
        for row in list["items"].as_array().context("会话列表格式错误")? {
            if row["source"] != client {
                continue;
            }
            let Some(raw) = row["id"].as_str() else {
                continue;
            };
            let id = raw.strip_prefix(&format!("{client}:")).unwrap_or(raw);
            if let Some(selected) = selected {
                if id != selected {
                    continue;
                }
                let detail = core
                    .request(
                        "session_detail",
                        json!({"id":raw,"messageTail":true,"messageLimit":100}),
                    )
                    .map_err(anyhow::Error::msg)?;
                ensure!(
                    detail["session"]["source"] == client && detail["session"]["id"] == raw,
                    "会话已变更"
                );
                let mut excerpts = vec![];
                for msg in detail["messages"].as_array().into_iter().flatten() {
                    if !matches!(msg["role"].as_str(), Some("user" | "assistant"))
                        || !msg["toolCall"].is_null()
                        || !msg["toolCallId"].is_null()
                    {
                        continue;
                    }
                    let Some(text) = msg["text"].as_str().filter(|v| !v.trim().is_empty()) else {
                        continue;
                    };
                    excerpts.push(json!({"role":msg["role"],"text":text.chars().take(12000).collect::<String>(),"truncated":text.chars().count()>12000}));
                }
                return Ok(
                    json!({"messages":excerpts,"tokens":detail["session"]["tokens"],"model":detail["session"]["model"]}),
                );
            }
            let active = loaded.remove(id);
            rows.push(json!({"id":id,"title":row["title"].as_str().unwrap_or("").chars().take(120).collect::<String>(),"cwd":row["cwd"],"state":row["state"],"live":active}));
        }
    }
    ensure!(selected.is_none(), "未找到本地会话正文，请重新读取列表");
    // Completion-only clients (e.g. TRAE) may not have a transcript on disk.
    if route(client) == "hook" {
        let mut events = Vec::new();
        if let Ok(files) = std::fs::read_dir(data.join("hooks/inbox")) {
            for entry in files.flatten().take(4000) {
                if !entry.file_type().is_ok_and(|t| t.is_file())
                    || !entry.metadata().is_ok_and(|m| m.len() < 65537)
                {
                    continue;
                }
                let Some(event) = std::fs::read(entry.path()).ok().and_then(|bytes| {
                    serde_json::from_slice::<agent_hud_agents::HookEvent>(&bytes).ok()
                }) else {
                    continue;
                };
                if event.source == client && event.kind == "completion" {
                    events.push((event.at_ms, event.session_id))
                }
            }
        }
        events.sort_unstable();
        for (_, raw) in events.iter().rev().take(200).rev() {
            let id = raw.strip_prefix(&format!("{client}:")).unwrap_or(raw);
            if !rows.iter().any(|r| r["id"] == id) && destination(client, id).is_ok() {
                rows.insert(
                    0,
                    json!({"id":id,"title":"已收到回合结束回调","state":"已结束"}),
                );
            }
        }
        rows.truncate(200);
    }
    for id in loaded {
        rows.insert(0, json!({"id":id,"title":"插件已连接","live":true}));
    }
    Ok(Value::Array(rows))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registry() -> Result<()> {
        let items = catalog(false)?;
        let ids = items.as_array().unwrap();
        let mut seen = HashSet::new();
        for item in ids {
            assert!(seen.insert(item["id"].as_str().unwrap()));
            if item["history"] != true {
                assert!(matches!(
                    item["id"].as_str().unwrap(),
                    "trae" | "trae-cn" | "codebuddy-cn" | "minimax-code"
                ));
            }
        }
        assert_eq!(seen.len(), 33);
        assert!(destination("cursor", "hi;exit").is_err());
        assert!(destination("antigravity", "abc").is_err());
        Ok(())
    }
    #[test]
    fn scoped_history() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let id = uuid::Uuid::new_v4().to_string();
        let file = temp
            .path()
            .join(format!("rollout-2026-10-19T00-00-00-{id}.jsonl"));
        let meta = json!({"timestamp":"2026-10-19T00:00:00Z","type":"session_meta","payload":{"id":id,"timestamp":"2026-10-19T00:00:00Z","cwd":"/w","source":"cli","originator":"codex_cli_rs"}});
        let task = json!({"timestamp":"2026-10-19T00:01:00Z","type":"event_msg","payload":{"type":"user_message","message":"hello"}});
        let body = json!({"type":"response_item","timestamp":"2026-10-19T00:01:01Z","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"hello"}]}});
        std::fs::write(&file, format!("{meta}\n{task}\n{body}\n"))?;
        let mut index = create_index(
            vec![SourceRoot {
                provider: "codex",
                path: temp.path().into(),
            }],
            vec![],
            vec![],
        )?;
        let rows = read_index("codex", temp.path(), None, index.as_mut())?;
        assert_eq!(rows[0]["id"], id, "{rows}");
        let detail = read_index("codex", temp.path(), Some(&id), index.as_mut())?;
        assert_eq!(detail["messages"][0]["text"], "hello", "{detail}");
        Ok(())
    }
}
