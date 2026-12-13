//! Only the opt-in shortcut directory is added to user PATH, never the whole app folder.
use anyhow::{ensure, Context, Result};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub fn bin(home: &Path) -> PathBuf {
    home.join(".workpartner/bin")
}
fn target(home: &Path) -> PathBuf {
    home.join(".workpartner/cli-location.txt")
}

pub fn forward(home: &Path, exe: &Path) -> Result<Option<PathBuf>> {
    if exe != bin(home).join("dwp.exe") {
        return Ok(None);
    }
    let dest = PathBuf::from(
        fs::read_to_string(target(home)).context("请在 WorkPartner 的接入指南中重新启用短命令")?,
    );
    ensure!(
        dest.is_absolute()
            && dest.file_name() == exe.file_name()
            && dest.is_file()
            && dest.canonicalize()? != exe.canonicalize()?,
        "原程序已移动，请在 WorkPartner 的接入指南中重新启用短命令"
    );
    Ok(Some(dest))
}

fn entry_matches(a: &str, b: &str) -> bool {
    a.trim()
        .trim_matches('"')
        .trim_end_matches('\\')
        .eq_ignore_ascii_case(b.trim_end_matches('\\'))
}

fn updated_path(old: &str, dir: &str, enable: bool) -> Result<String> {
    ensure!(
        !dir.contains([';', '%', '"']),
        "短命令目录包含不支持的 PATH 字符"
    );
    let present = old.split(';').any(|x| entry_matches(x, dir));
    if present == enable {
        return Ok(old.to_owned());
    }
    if !enable {
        return Ok(old
            .split(';')
            .filter(|x| !entry_matches(x, dir))
            .collect::<Vec<_>>()
            .join(";"));
    }
    let mut value = old.to_owned();
    if !old.is_empty() && !old.ends_with(';') {
        value.push(';')
    }
    value.push_str(dir);
    ensure!(value.encode_utf16().count() < 32767, "用户 PATH 已满");
    Ok(value)
}

fn install_files(home: &Path, exe: &Path) -> Result<()> {
    let dir = bin(home);
    let shim = dir.join("dwp.exe");
    ensure!(
        exe.is_absolute() && exe.is_file() && exe != shim && exe.file_name() == shim.file_name(),
        "请保留原安装目录中的 dwp.exe"
    );
    fs::create_dir_all(&dir)?;
    let location = target(home);
    let owned = location.is_file();
    for entry in fs::read_dir(&dir)? {
        let file = entry?;
        ensure!(
            owned && file.path() == shim && file.file_type()?.is_file(),
            "短命令目录已有其他文件，未修改 PATH"
        );
    }
    // No shell parsing. The launcher always delegates to the current portable CLI.
    if !shim.exists() {
        let mut out = fs::File::create_new(&shim)?;
        let mut src = fs::File::open(exe)?;
        if let Err(e) = std::io::copy(&mut src, &mut out).and_then(|_| out.sync_all()) {
            drop(out);
            let _ = fs::remove_file(&shim);
            return Err(e.into());
        }
    }
    let mut temp = tempfile::NamedTempFile::new_in(location.parent().unwrap())?;
    use std::io::Write;
    temp.write_all(exe.to_str().context("安装目录不是有效 Unicode")?.as_bytes())?;
    temp.persist(location)?;
    Ok(())
}

#[cfg(windows)]
fn registry_path(key: &windows_registry::Key) -> Result<(String, bool)> {
    use windows_registry::Type;
    match key.get_type("Path") {
        Ok(ty) => {
            ensure!(
                matches!(ty, Type::String | Type::ExpandString),
                "无法安全读取用户 PATH"
            );
            Ok((key.get_string("Path")?, matches!(ty, Type::ExpandString)))
        }
        Err(e) if e.code().0 as u32 == 0x80070002 => Ok((String::new(), true)),
        Err(e) => Err(e.into()),
    }
}

#[cfg(windows)]
pub fn enabled(home: &Path, exe: &Path) -> bool {
    let Ok(key) = windows_registry::CURRENT_USER.open("Environment") else {
        return false;
    };
    let Ok((path, _)) = registry_path(&key) else {
        return false;
    };
    let dir = bin(home);
    path.split(';')
        .any(|s| entry_matches(s, &dir.to_string_lossy()))
        && dir.join("dwp.exe").is_file()
        && fs::read_to_string(target(home)).is_ok_and(|p| Path::new(&p) == exe)
}

#[cfg(windows)]
pub fn configure(home: &Path, exe: &Path, enable: bool) -> Result<()> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
    };
    let dir = bin(home);
    let key = windows_registry::CURRENT_USER
        .options()
        .read()
        .write()
        .open("Environment")?;
    let (old, expand) = registry_path(&key)?;
    let new = updated_path(&old, &dir.to_string_lossy(), enable)?;
    if enable {
        for folder in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
            if folder == dir || folder == exe.parent().unwrap() {
                continue;
            }
            ensure!(
                !["exe", "cmd", "com", "bat", "ps1"]
                    .iter()
                    .any(|ext| folder.join(format!("dwp.{ext}")).is_file()),
                "PATH 中已有其他 dwp 命令，请检查冲突。未修改 PATH。"
            );
        }
        install_files(home, exe)?;
    }
    if old != new {
        ensure!(registry_path(&key)? == (old, expand), "PATH 已变化，请重试");
        if expand {
            key.set_expand_string("Path", new)?
        } else {
            key.set_string("Path", new)?
        }
        let msg: Vec<u16> = "Environment\0".encode_utf16().collect();
        std::thread::spawn(move || unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                0,
                msg.as_ptr() as isize,
                SMTO_ABORTIFHUNG,
                1000,
                std::ptr::null_mut(),
            );
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn path_and_moved_install() -> Result<()> {
        let old = r"%SystemRoot%\tool;D:\Other Tools";
        let dir = r"D:\中文\bin";
        let path = updated_path(old, dir, true)?;
        assert_eq!(updated_path(&path, dir, true)?, path);
        assert_eq!(updated_path(&path, dir, false)?, old);
        let temp = tempfile::tempdir()?;
        let home = temp.path();
        let shim = bin(home).join("dwp.exe");
        for folder in ["中文 路径 & It's; $tools", "新位置"] {
            fs::create_dir(home.join(folder))?;
            let exe = home.join(folder).join("dwp.exe");
            fs::write(&exe, "sample")?;
            install_files(home, &exe)?;
            assert_eq!(forward(home, &shim)?, Some(exe));
        }
        Ok(())
    }
}
