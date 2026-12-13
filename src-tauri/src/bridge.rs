use agent_hud_platform::{
    claude_plugin as claude, deepseek_plugin as dsh, delivery::*, hooks, hud_tools::Places,
};
use anyhow::{bail, ensure, Context, Result};
use desktop_work_partner::{clients::*, store::root_dir};
use serde_json::{json, Value};
use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub fn home() -> Result<PathBuf> {
    if std::env::var_os("DWP_HOME").is_some() {
        return Ok(root_dir().join("test-home"));
    }
    dirs::home_dir().context("找不到用户目录")
}
fn external<T>(value: Result<T, String>) -> Result<T> {
    value.map_err(anyhow::Error::msg)
}
fn claude_command(args: Vec<String>) -> Result<()> {
    ensure!(
        std::env::var_os("DWP_HOME").is_none(),
        "隔离模式下不运行 Claude 安装命令"
    );
    let path = agent_hud_platform::client_executable("claude")
        .context("找不到 Claude Code，请先安装客户端")?;
    ensure!(
        path.is_absolute()
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe")),
        "需要原生 claude.exe"
    );
    let mut child = Command::new(path)
        .args(args)
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(
                status.success(),
                "Claude Code 未完成插件操作，请检查客户端的插件设置"
            );
            return Ok(());
        }
        if start.elapsed() > Duration::from_secs(45) {
            let _ = child.kill();
            let _ = child.wait();
            bail!("Claude Code 插件操作超时，请检查客户端")
        }
        std::thread::sleep(Duration::from_millis(120));
    }
}

fn setup(client: &str, enable: bool, root: &Path, ctx: &hooks::InstallContext) -> Result<String> {
    let places = Places::new(&ctx.home, &ctx.environment);
    let channel = root.join("hook-channel");
    fs::create_dir_all(root)?;
    if enable {
        private_dir(&channel)?;
    }
    match client {
        "claude" => {
            let folder = root.join("claude-plugin");
            let ours = claude::installed_from(&places.claude, &folder);
            ensure!(
                ours || (!claude::installed(&places.claude)
                    && claude::marketplace_folder(&places.claude).is_none()),
                "检测到其他 Agent HUD 插件，未覆盖。请使用 Skill 或先在原应用卸载插件。"
            );
            if enable {
                external(
                    claude::ClaudeChannel::new(root.join("claude-channel")).prepare_plugin(&folder),
                )?;
                if !ours {
                    claude_command(claude::install_arguments(&folder))?;
                }
                ensure!(
                    claude::installed_from(&places.claude, &folder),
                    "未确认插件安装，请检查 Claude Code 设置"
                );
            } else if ours {
                for args in claude::remove_arguments() {
                    claude_command(args)?;
                }
            }
        }
        "deepseek" => {
            let dir = dsh::channel_directory(root);
            let folder = dsh::plugin_directory(root);
            let file = folder.join(dsh::file_name());
            ensure!(places.deepseek.is_absolute(), "Harness 目录需为绝对路径");
            ensure!(
                !dsh::installed(&places) || dsh::installed_as(&places, &file, &dir),
                "检测到其他 Harness 插件，未覆盖已有设置"
            );
            if enable {
                let file =
                    external(dsh::DeepSeekChannel::new(dir.clone()).prepare_plugin(&folder))?;
                external(dsh::set_row(&places, Some((&file, &dir))))?;
            } else if dsh::installed_as(&places, &file, &dir) {
                external(dsh::set_row(&places, None))?;
            }
        }
        _ if route(client) == "observer" => {
            let plan = external(hooks::observer_plan(ctx, client, enable, Some(&channel)))?;
            if plan.path.exists() {
                let body = fs::read_to_string(&plan.path)?;
                ensure!(
                    body.contains(&serde_json::to_string(&channel)?),
                    "已存在其他程序的观察插件，未修改"
                );
                if !enable {
                    let ours = external(hooks::observer_plan(ctx, client, true, Some(&channel)))?;
                    ensure!(!ours.changed, "观察插件已被修改，已保留");
                }
            }
            external(hooks::apply_observer_plan(&plan))?;
        }
        _ if route(client) == "hook" => {
            let plans = external(
                hooks::install_plans(ctx, client, "--completion-hook", enable)
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>(),
            )?;
            ensure!(!plans.is_empty(), "没有可用的回调配置");
            for plan in &plans {
                if let Ok(body) = fs::read_to_string(&plan.configuration) {
                    ensure!(
                        !body.contains("agent-hud") && !body.contains("Agent HUD"),
                        "存在其他 Agent HUD 回调，已保留原配置"
                    );
                }
            }
            for plan in plans {
                external(hooks::apply_plan(&plan))?;
            }
        }
        _ => bail!("此客户端不需要安装本机接收组件"),
    }
    Ok(if enable {
        "接收组件已配置，请重启客户端并重新读取会话。"
    } else {
        "已移除接收组件。"
    }
    .to_owned())
}

#[tauri::command]
pub async fn adapter(action: String, client: String) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<Value> {
        match action.as_str() {
            "catalog" => catalog(true),
            "sessions" => sessions(&client),
            "install" | "remove" => {
                ensure!(supported(&client), "未知客户端");
                let exe = std::env::current_exe()?.with_file_name("dwp.exe");
                let context = hooks::InstallContext {
                    home: home()?,
                    environment: if std::env::var_os("DWP_HOME").is_some() {
                        Default::default()
                    } else {
                        std::env::vars().collect()
                    },
                    executable: exe.clone(),
                    canonical_executable: Some(exe),
                };
                Ok(json!(setup(
                    &client,
                    action == "install",
                    &channel_root(),
                    &context
                )?))
            }
            _ => bail!("未知操作"),
        }
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}

pub fn send(
    root: &Path,
    client: &str,
    session: &str,
    id: &str,
    text: &str,
) -> Result<&'static str> {
    destination(client, session)?;
    ensure!(
        matches!(route(client), "plugin" | "observer" | "hook"),
        "未启用此通道"
    );
    if route(client) == "hook" || route(client) == "observer" {
        private_dir(&root.join("hook-channel"))?
    }
    let provider = Provider::parse(client).context("未知投递通道")?;
    let paths = LocalClientPaths {
        claude_channel: root.join("claude-channel"),
        codex_data: root.join("unused"),
        receipts: root.join("receipts"),
    };
    let target = SessionTarget {
        provider,
        session_id: session.into(),
        thread_id: None,
        parent_id: None,
    };
    let service = LocalClients::new(paths, vec![target])?
        .recording_deliveries(Some(root.to_owned()))
        .with_deepseek_channel(Some(dsh::channel_directory(root)));
    let request = SendRequest {
        provider,
        session_id: session.into(),
        request_id: format!("dwp-{id}"),
        text: text.into(),
        form: PromptForm::Own,
        operation: Operation::Enqueue,
        expected_turn_id: None,
        model: None,
        reasoning_effort: None,
        permission: None,
        images: vec![],
    };
    let receipt = service.send_as(
        request,
        Asked {
            agent: Some(client),
            ..Default::default()
        },
        std::time::SystemTime::now(),
    )?;
    Ok(match receipt.state {
        DeliveryState::Waiting | DeliveryState::Queued => "waiting",
        DeliveryState::Taken | DeliveryState::Started => "taken",
        _ => "unknown",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_receivers_in_empty_profile() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let home = temp.path().join("home");
        fs::create_dir_all(&home)?;
        let exe = temp.path().join("dwp.exe");
        fs::write(&exe, [])?;
        let ctx = hooks::InstallContext {
            home: home.clone(),
            environment: [
                ("APPDATA".into(), home.join("Roaming").display().to_string()),
                (
                    "LOCALAPPDATA".into(),
                    home.join("Local").display().to_string(),
                ),
            ]
            .into(),
            executable: exe.clone(),
            canonical_executable: Some(exe),
        };
        let root = temp.path().join("native");
        let mut failures = vec![];
        for client in [
            "cursor",
            "workbuddy",
            "trae",
            "trae-cn",
            "qoder",
            "qoder-cn",
            "qoder-work",
            "zcode",
            "kimi",
            "pi",
            "opencode",
            "deepseek",
        ] {
            if route(client) == "hook" && !hooks::launches_here(client) {
                // Still exercise the complete mailbox path for a manually configured hook.
                let id = client.replace('-', "_");
                let result = send(&root, client, &id, &id, "manual callback test");
                if !matches!(result, Ok("waiting")) {
                    failures.push(format!("{client}: {result:?}"))
                }
                continue;
            }
            let outcome =
                setup(client, true, &root, &ctx).and_then(|_| setup(client, false, &root, &ctx));
            if let Err(e) = outcome {
                failures.push(format!("{client}: {e}"))
            }
        }
        assert!(failures.is_empty(), "{failures:?}");
        Ok(())
    }
    #[test]
    fn cursor_only_delivers_to_selected_session() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        private_dir(&root.join("hook-channel"))?;
        assert_eq!(send(root, "cursor", "abc", "msg1", "read this")?, "waiting");
        let args = vec!["dwp".into(), "--completion-hook".into(), "cursor".into()];
        for (id, wanted) in [("def", false), ("abc", true), ("abc", false)] {
            let stop = serde_json::to_vec(
                &json!({"conversation_id":id,"generation_id":"turn","status":"completed","hook_event_name":"stop","workspace_roots":["/work"]}),
            )?;
            let mut out = vec![];
            assert_eq!(
                hooks::handle_with_io(&args, root, &mut stop.as_slice(), &mut out),
                Some(0)
            );
            let reply: Value = serde_json::from_slice(&out)?;
            assert_eq!(reply["followup_message"] == "read this", wanted, "{reply}");
        }
        Ok(())
    }
    #[test]
    fn plugin_mailboxes() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        for (client, id) in [
            ("claude", uuid::Uuid::new_v4().to_string()),
            ("deepseek", format!("session-{}", uuid::Uuid::new_v4())),
        ] {
            let channel = root.join(format!("{client}-channel"));
            fs::create_dir_all(channel.join("sessions"))?;
            fs::create_dir_all(channel.join("prompts"))?;
            fs::write(
                channel.join("sessions").join(format!("{id}.json")),
                json!({"sessionId":id,"pid":std::process::id(),"version":2}).to_string(),
            )?;
            assert!(live(root, client).contains(&id), "{client}");
            let status = send(root, client, &id, "msg-test", "hi")?;
            assert_eq!(status, "waiting", "{client}");
        }
        Ok(())
    }
}
