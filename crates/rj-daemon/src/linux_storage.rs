use rj_ipc::Settings;
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use zeroize::{Zeroize, Zeroizing};

pub fn root(_: bool) -> io::Result<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .ok_or(io::ErrorKind::NotFound)?;
    let dir = base.join("rj-connect");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    Ok(dir)
}
#[derive(Default)]
pub struct Profile {
    pub settings: Settings,
    pub password: String,
}
impl Drop for Profile {
    fn drop(&mut self) {
        self.password.zeroize()
    }
}
fn secret(action: &str) -> Command {
    let mut cmd = Command::new("/usr/bin/secret-tool");
    cmd.arg(action);
    if action == "store" {
        cmd.arg("--label=RJ Connect");
    }
    cmd.args(["application", "rj-connect"]);
    cmd
}
impl Profile {
    pub fn load(dir: &Path) -> io::Result<Self> {
        let bytes = match fs::read(dir.join("settings.json")) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let settings: Settings = serde_json::from_slice(&bytes)?;
        let mut password = String::new();
        if settings.remember && !settings.account.is_empty() {
            if let Ok(out) = secret("lookup").output() {
                let bytes = Zeroizing::new(out.stdout);
                if out.status.success() {
                    if let Ok((account, mut pass)) =
                        serde_json::from_slice::<(String, String)>(&bytes)
                    {
                        if account == settings.account {
                            password = std::mem::take(&mut pass);
                        }
                        pass.zeroize();
                    }
                }
            }
        }
        Ok(Self { settings, password })
    }
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        let mut settings = self.settings.clone();
        if settings.remember && !self.password.is_empty() {
            let saved = (|| -> io::Result<bool> {
                let mut child = secret("store").stdin(Stdio::piped()).spawn()?;
                let bytes =
                    Zeroizing::new(serde_json::to_vec(&(&settings.account, &self.password))?);
                let result = child.stdin.take().unwrap().write_all(&bytes);
                Ok(child.wait()?.success() && result.is_ok())
            })();
            if !matches!(saved, Ok(true)) {
                return Err(io::Error::other("Secret Service unavailable"));
            }
        } else {
            if fs::read(dir.join("settings.json"))
                .ok()
                .and_then(|b| serde_json::from_slice::<Settings>(&b).ok())
                .is_some_and(|old| old.remember && !old.account.is_empty())
            {
                let status = secret("clear").status()?;
                if !status.success() {
                    return Err(io::Error::other("Cannot clear saved credentials"));
                }
            }
            settings.remember = false;
            settings.autoconnect = false;
        }
        let tmp = dir.join("settings.tmp");
        fs::write(&tmp, serde_json::to_vec(&settings)?)?;
        fs::rename(tmp, dir.join("settings.json"))
    }
}
