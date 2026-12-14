//! Access rules belong to the sharing device. Never accept a policy in a peer packet.
//! Pairing authenticates the device. Member names are asserted by that trusted device.
use crate::store::{now, valid, Store};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::PathBuf, sync::Mutex};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Screen {
    Deny,
    Ask,
    Auto,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Files {
    Deny,
    Read,
    Write,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Rules {
    #[serde(default)]
    screen: BTreeMap<String, Screen>,
    #[serde(default)]
    files: BTreeMap<String, Files>,
}
pub fn device(s: &Store, slot: &str) -> Result<String> {
    if slot == "local" {
        s.device()
    } else {
        s.peer(slot, "id")?.context("设备未配对")
    }
}
fn key(slot: &str, id: &str) -> String {
    format!("{slot}_access:{id}")
}
fn full(slot: &str, actor: &str) -> String {
    if slot == "local" {
        actor.into()
    } else {
        format!("{slot}/{actor}")
    }
}
pub fn member(s: &Store, slot: &str, actor: &str) -> Result<bool> {
    if !valid(actor) {
        return Ok(false);
    }
    if slot == "local" {
        return Ok(actor != "user" && s.known(actor)?);
    }
    Ok(actor == "user" || s.directory()?.iter().any(|a| a.id == full(slot, actor)))
}
impl Rules {
    pub fn load(s: &Store, slot: &str) -> Result<Self> {
        let id = device(s, slot)?;
        if let Some(body) = s.get(&key(slot, &id))? {
            return Ok(serde_json::from_str(&body)?);
        }
        // Old opt-ins allow a prompt only, never automatic viewing.
        let mut rules = Self::default();
        if let Some(prefs) = s.get("prefs")? {
            let value: Value = serde_json::from_str(&prefs)?;
            if let Some(entries) = value.as_object() {
                let prefix = if slot == "local" {
                    String::new()
                } else {
                    format!("{slot}/")
                };
                for (name, v) in entries {
                    let Some(who) = name.strip_prefix("features-") else {
                        continue;
                    };
                    let Some(actor) = who.strip_prefix(&prefix) else {
                        continue;
                    };
                    if valid(actor) && actor != "user" && v[5] == true {
                        rules.screen.insert(actor.into(), Screen::Ask);
                    }
                }
            }
        }
        Ok(rules)
    }
    fn save(&self, s: &Store, slot: &str) -> Result<()> {
        s.put(&key(slot, &device(s, slot)?), &serde_json::to_string(self)?)
    }
    pub fn screen(&self, actor: &str) -> Screen {
        self.screen.get(actor).copied().unwrap_or_else(|| {
            if actor == "user" {
                Screen::Ask
            } else {
                self.screen.get("*").copied().unwrap_or(Screen::Deny)
            }
        })
    }
    pub fn files(&self, actor: &str, writable: bool) -> Files {
        let grant = self
            .files
            .get(actor)
            .or_else(|| {
                if actor == "user" {
                    None
                } else {
                    self.files.get("*")
                }
            })
            .copied()
            .unwrap_or(Files::Write);
        if !writable && grant == Files::Write {
            Files::Read
        } else {
            grant
        }
    }
    pub fn files_scoped(&self) -> bool {
        !self.files.is_empty()
    }
    fn auto_configured(&self) -> bool {
        self.screen.values().any(|v| *v == Screen::Auto)
    }
}

pub fn reset_files(s: &Store, slot: &str, initial: Option<&str>, write: bool) -> Result<()> {
    let mut rules = Rules::load(s, slot)?;
    rules.files.clear();
    // Previously shared folders retain their existing scope until unshared.
    if let Some(actor) = initial {
        ensure!(member(s, slot, actor)?, "请选择有效的初始访问对象");
        rules.files.insert("*".into(), Files::Deny);
        rules.files.insert("user".into(), Files::Deny);
        rules
            .files
            .insert(actor.into(), if write { Files::Write } else { Files::Read });
    }
    rules.save(s, slot)
}

#[derive(Deserialize)]
pub struct Change {
    slot: String,
    device: String,
    actor: String,
    resource: String,
    level: String,
    #[serde(default)]
    share: Option<String>,
}
pub fn change(s: &Store, c: Change) -> Result<()> {
    let tx = s.write_tx()?;
    let slot = &c.slot;
    ensure!(device(s, slot)? == c.device, "设备已变更");
    let actor = c.actor.as_str();
    ensure!(
        actor == "*" || member(s, slot, actor)?,
        "请选择这台设备的现有成员"
    );
    let mut rules = Rules::load(s, slot)?;
    let inherit = c.level == "inherit";
    ensure!(!inherit || !matches!(actor, "user" | "*"), "不能继承此规则");
    match c.resource.as_str() {
        "screen" => {
            if inherit {
                rules.screen.remove(actor);
            } else {
                rules
                    .screen
                    .insert(actor.into(), serde_json::from_value(json!(c.level))?);
            }
        }
        "files" => {
            ensure!(
                slot != "local" && c.share.is_some() && c.share == s.peer(slot, "share")?,
                "目录已变更，请重新选择"
            );
            if inherit {
                rules.files.remove(actor);
            } else {
                let level: Files = serde_json::from_value(json!(c.level))?;
                ensure!(
                    level != Files::Write || s.peer(slot, "write")?.as_deref() == Some("1"),
                    "本机只开放了只读访问"
                );
                rules.files.insert(actor.into(), level);
            }
        }
        _ => anyhow::bail!("未知权限类型"),
    }
    rules.save(s, slot)?;
    tx.commit()?;
    if c.resource == "screen" {
        crate::space::revoke(slot);
    }
    Ok(())
}

// The picker lives in the main WebView. This lease never persists across restarts.
// A fresh opaque ID binds each automatic watch to precisely one chosen stream.
#[derive(Serialize, Clone)]
struct Source {
    #[serde(skip)]
    root: PathBuf,
    slot: String,
    device: String,
    id: String,
    // None keeps this particular picker session open without a wall-clock deadline.
    expires: Option<i64>,
    #[serde(skip)]
    beat: i64,
}
static SOURCES: Mutex<Vec<Source>> = Mutex::new(Vec::new());
fn current(s: &Store, source: &Source) -> bool {
    source.root == s.root
        && source.expires.is_none_or(|deadline| now() < deadline)
        && now() - source.beat < 12000
        && device(s, &source.slot).ok().as_ref() == Some(&source.device)
        && (source.slot == "local" || s.online(&source.slot))
}
pub fn prepare(
    s: &Store,
    slot: &str,
    expected: &str,
    minutes: i64,
    expected_screen: &Value,
) -> Result<String> {
    let expires = match minutes {
        0 => None,
        15 | 60 | 240 | 1440 => Some(now() + minutes * 60000),
        _ => anyhow::bail!("请选择有效时长"),
    };
    ensure!(
        device(s, slot)? == expected && (slot == "local" || s.online(slot)),
        "设备已离线或变更"
    );
    let rules = Rules::load(s, slot)?;
    ensure!(
        &json!(rules.screen) == expected_screen,
        "授权对象已变更，请重新选择"
    );
    ensure!(rules.auto_configured(), "请先指定自动放行对象");
    let mut sources = SOURCES.lock().unwrap();
    ensure!(
        !sources.iter().any(|g| g.slot == slot && current(s, g)),
        "这台设备已有分享源"
    );
    let id = uuid::Uuid::new_v4().simple().to_string();
    sources.push(Source {
        root: s.root.clone(),
        slot: slot.into(),
        device: expected.into(),
        id: id.clone(),
        expires,
        beat: now(),
    });
    Ok(id)
}
pub fn heartbeat(s: &Store, id: &str) -> Result<()> {
    let mut sources = SOURCES.lock().unwrap();
    let source = sources
        .iter_mut()
        .find(|g| g.id == id && current(s, g))
        .context("自动放行已结束")?;
    source.beat = now();
    Ok(())
}
pub fn source(s: &Store, slot: &str) -> Option<String> {
    SOURCES
        .lock()
        .unwrap()
        .iter()
        .find(|g| g.slot == slot && current(s, g))
        .map(|g| g.id.clone())
}
pub fn revoke(slot: &str) {
    SOURCES
        .lock()
        .unwrap()
        .retain(|g| !slot.is_empty() && g.slot != slot);
}
pub fn stop(s: &Store, id: &str) {
    SOURCES
        .lock()
        .unwrap()
        .retain(|g| g.root != s.root || g.id != id);
}
pub fn snapshot(s: &Store) -> Result<Value> {
    let mut rules = json!({});
    for slot in s.slots()?.into_iter().chain(["local".to_owned()]) {
        if slot == "local" || s.peer(&slot, "id")?.is_some() {
            rules[&slot] = json!(Rules::load(s, &slot)?);
        }
    }
    let mut sources = SOURCES.lock().unwrap();
    sources.retain(|g| g.root != s.root || current(s, g));
    Ok(
        json!({"rules":rules,"sources":sources.iter().filter(|g|g.root==s.root).collect::<Vec<_>>()}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rules_and_source_expiry() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let s = Store::open(temp.path())?;
        let slot = "peer7";
        s.put("peer7_id", "seven")?;
        s.put("peer7_last", &now().to_string())?;
        s.put(
            "prefs",
            r#"{"features-peer7/art":[0,0,0,0,0,true],"features-peer8/other":[0,0,0,0,0,true]}"#,
        )?;
        let mut rules = Rules::load(&s, slot)?;
        assert_eq!(rules.screen("art"), Screen::Ask);
        assert_eq!(rules.screen("other"), Screen::Deny);
        assert_eq!(rules.screen("user"), Screen::Ask);
        rules.screen.insert("*".into(), Screen::Auto);
        rules.files.insert("*".into(), Files::Deny);
        rules.files.insert("art".into(), Files::Write);
        rules.save(&s, slot)?;
        let rules = Rules::load(&s, slot)?;
        assert_eq!(rules.screen("other"), Screen::Auto);
        assert_eq!(rules.screen("art"), Screen::Ask);
        assert_eq!(rules.screen("user"), Screen::Ask);
        assert_eq!(rules.files("art", false), Files::Read);
        assert_eq!(rules.files("other", true), Files::Deny);
        assert_eq!(rules.files("user", true), Files::Write);
        let expected = json!(rules.screen);
        assert!(prepare(&s, slot, "seven", 15, &json!({})).is_err());
        assert!(prepare(&s, slot, "eight", 15, &expected).is_err());
        assert!(prepare(&s, slot, "seven", -1, &expected).is_err());
        let id = prepare(&s, slot, "seven", 15, &expected)?;
        heartbeat(&s, &id)?;
        assert!(source(&s, "peer8").is_none());
        assert!(prepare(&s, slot, "seven", 15, &expected).is_err());
        SOURCES
            .lock()
            .unwrap()
            .iter_mut()
            .find(|x| x.id == id)
            .unwrap()
            .expires = Some(now() - 1);
        assert!(heartbeat(&s, &id).is_err());
        assert!(source(&s, slot).is_none());
        let next = prepare(&s, slot, "seven", 0, &expected)?;
        heartbeat(&s, &next)?;
        let state = snapshot(&s)?;
        assert_eq!(state["sources"][0]["id"], next);
        assert_eq!(state["sources"][0].get("expires"), Some(&Value::Null));
        assert_eq!(source(&s, slot).as_deref(), Some(next.as_str()));
        SOURCES
            .lock()
            .unwrap()
            .iter_mut()
            .find(|x| x.id == next)
            .unwrap()
            .beat = now() - 13000;
        assert!(source(&s, slot).is_none());
        revoke(slot);
        Ok(())
    }
}
