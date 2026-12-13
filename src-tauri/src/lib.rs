pub mod link;
pub mod shortcut;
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
