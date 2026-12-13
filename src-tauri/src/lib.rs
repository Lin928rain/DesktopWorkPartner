pub mod link;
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
    fn routed_mail_survives_restart() -> Result<()> {
        let (s, p) = scratch()?;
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
