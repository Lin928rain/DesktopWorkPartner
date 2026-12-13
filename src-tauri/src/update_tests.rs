use super::*;
use ed25519_dalek::{Signer, SigningKey};
use serde_json::json;

fn sample() -> Release {
    Release {
        app: "app.desktopworkpartner.desktop".into(),
        target: "windows-x86_64".into(),
        version: "0.10.0".into(),
        notes: "Notes".into(),
        size: 4,
        sha256: format!("{:x}", Sha256::digest(b"demo")),
    }
}

#[test]
fn strict_signature_and_semver() -> Result<()> {
    let key = SigningKey::from_bytes(&rand::random());
    let payload = serde_json::to_string(&sample())?;
    let signature = STANDARD.encode(key.sign(payload.as_bytes()).to_bytes());
    let doc = json!({"payload":payload,"signature":signature}).to_string();
    let r = verify(doc.as_bytes(), &key.verifying_key())?;
    assert!(newer(&r, "0.9.8")?);
    assert!(!newer(&r, "0.10.0")?);
    assert!(!newer(&r, "1.0.0")?);
    assert!(verify(
        doc.replace("0.10.0", "9.10.0").as_bytes(),
        &key.verifying_key()
    )
    .is_err());
    Ok(())
}

#[test]
fn reject_bad_downloads() {
    for data in ["dem", "demo!", "Demo"] {
        assert!(download(data.as_bytes(), &sample(), |_| {}).is_err())
    }
    assert_eq!(download(&b"demo"[..], &sample(), |_| {}).unwrap(), b"demo");
}

#[test]
fn failed_restart_restores_both() -> Result<()> {
    let root = tempfile::tempdir()?;
    let stage = tempfile::tempdir_in(root.path())?;
    for name in PROGRAMS {
        fs::write(root.path().join(name), "old")?;
        fs::write(stage.path().join(name), "new")?;
    }
    assert!(swap(root.path(), stage.path(), || anyhow::bail!("launch failed")).is_err());
    for name in PROGRAMS {
        assert_eq!(fs::read(root.path().join(name))?, b"old");
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let _file = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(root.path().join(PROGRAMS[1]))?;
        assert!(swap(root.path(), stage.path(), || Ok(())).is_err());
        assert_eq!(fs::read(root.path().join(PROGRAMS[0]))?, b"old");
    }
    swap(root.path(), stage.path(), || Ok(()))?;
    for name in PROGRAMS {
        assert_eq!(fs::read(root.path().join(name))?, b"new");
    }
    Ok(())
}

#[test]
#[ignore = "requires a locally signed release"]
fn signed_portable_release() -> Result<()> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../release");
    let key = STANDARD.decode(include_str!("../update.pub").trim())?;
    let r = verify(
        &fs::read(path.join("latest.json"))?,
        &VerifyingKey::from_bytes(key.as_slice().try_into()?)?,
    )?;
    assert_eq!(r.version, VERSION);
    let zip = fs::File::open(path.join(format!("WorkPartner-{VERSION}-win-x64.zip")))?;
    let data = download(zip, &r, |_| {})?;
    let stage = tempfile::tempdir()?;
    unpack(&data, VERSION, stage.path())?;
    for name in PROGRAMS {
        assert_eq!(
            Sha256::digest(fs::read(
                path.join(format!("WorkPartner-{VERSION}-win-x64/{name}"))
            )?),
            Sha256::digest(fs::read(stage.path().join(name))?)
        );
    }
    Ok(())
}
