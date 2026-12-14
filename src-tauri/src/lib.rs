pub mod access;
mod capture;
pub mod clients;
pub mod flow;
pub mod link;
pub mod shortcut;
pub mod space;
pub mod store;

#[cfg(test)]
mod tests {
    use super::store::*;
    use anyhow::Result;
    pub fn scratch() -> Result<(Store, std::path::PathBuf)> {
        let path = std::env::temp_dir().join(format!("workpartner-test-{}", uuid::Uuid::new_v4()));
        Ok((Store::open(&path)?, path))
    }
    #[test]
    fn codex_binding_is_explicit_and_revocable() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let s = Store::open(temp.path())?;
        let id = uuid::Uuid::new_v4().to_string();
        s.save_agent("a", "A", "")?;
        s.save_agent("b", "B", "")?;
        let send = || {
            s.send(Send {
                sender: "user".into(),
                dest: "a".into(),
                text: "hi".into(),
                ..Default::default()
            })
        };
        send()?;
        assert!(s.bind_codex("user", &id).is_err());
        assert!(s.bind_codex("a", "malformed").is_err());
        s.bind_codex("a", &id)?;
        assert!(s.bind_codex("b", &id).is_err());
        assert_eq!(s.snapshot()?["codex"]["a"]["wake"], false);
        s.codex_wake("a", &id, true)?;
        assert_eq!(s.snapshot()?["codex"]["a"]["wake"], true);
        assert!(s.codex_wake("b", &id, true).is_err());
        assert!(s.snapshot()?["codex"]["a"]["status"].is_null());
        let msg = send()?;
        assert!(!s.insert(&msg)?);
        assert_eq!(s.snapshot()?["codex"]["a"]["status"], "pending");
        s.bind_codex("a", "")?;
        assert_eq!(
            s.db.query_row("SELECT status FROM codex_jobs", [], |r| r
                .get::<_, String>(0))?,
            "cancelled"
        );
        assert_eq!(s.snapshot()?["codex"], serde_json::json!({}));
        assert!(s.get("wake:a")?.is_none());
        s.set_client("a", "cursor")?;
        assert!(s.bind_codex("a", &id).is_err());
        s.bind_session("a", "cursor", "session-one")?;
        assert!(s.set_client("a", "opencode").is_err());
        assert_eq!(s.snapshot()?["codex"]["a"]["thread"], "session-one");
        Ok(())
    }
    #[test]
    fn empty_directory_and_legacy_presets() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let s = Store::open(root)?;
        assert!(s.agents()?.is_empty());
        for (id, name, role) in [
            ("codex", "Codex", "后端 · 工程排查"),
            ("claude", "Claude Code", "前端 · 动效设计"),
            ("agy", "Antigravity", "调研 · 创意构思"),
        ] {
            s.save_agent(id, name, role)?;
        }
        s.save_agent("local", "自定义", "")?;
        s.send(Send {
            sender: "claude".into(),
            dest: "user".into(),
            text: "hi".into(),
            ..Default::default()
        })?;
        s.set_pref("eyes-agy", serde_json::json!([1, 2]))?;
        s.db.execute("DELETE FROM config WHERE k='manual_members'", [])?;
        drop(s);
        let s = Store::open(root)?;
        assert_eq!(s.agents()?.len(), 3);
        assert!(!s.known("codex")? && s.known("agy")? && s.known("claude")? && s.known("local")?);
        assert!(s.task("codex", "hidden").is_err());
        assert_eq!(s.inbox("user", None, false, 1)?[0].text, "hi");
        s.save_agent("codex", "Codex", "后端 · 工程排查")?;
        drop(s);
        assert_eq!(Store::open(root)?.agents()?.len(), 4);
        Ok(())
    }
    #[test]
    fn routed_mail_survives_restart() -> Result<()> {
        let (s, p) = scratch()?;
        s.save_agent("codex", "Codex", "")?;
        s.save_agent("claude", "Claude Code", "")?;
        let m = s.send(Send {
            sender: "codex".into(),
            dest: "user".into(),
            session: Some("thread1".into()),
            text: "原文".into(),
            ..Default::default()
        })?;
        drop(s);
        let s = Store::open(&p)?;
        assert!(s
            .send(Send {
                sender: "claude".into(),
                parent: Some(m.id.clone()),
                text: "误投".into(),
                ..Default::default()
            })
            .is_err());
        let r = s.send(Send {
            sender: "user".into(),
            parent: Some(m.id.clone()),
            text: "回复".into(),
            ..Default::default()
        })?;
        assert_eq!(r.topic, m.topic);
        assert_eq!(r.dest, "codex");
        assert!(s.inbox("codex", None, false, 1)?.is_empty());
        assert_eq!(s.inbox("codex", Some("thread1"), true, 1)?.len(), 1);
        s.mark(&r.id, "codex", Some("thread1"))?;
        assert!(s.inbox("codex", Some("thread1"), true, 1)?.is_empty());
        drop(s);
        std::fs::remove_dir_all(p)?;
        Ok(())
    }
}
