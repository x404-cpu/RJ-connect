use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{self, Read},
    mem::size_of,
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt},
    path::{Component, Path, PathBuf, Prefix},
    process,
    time::{Duration, SystemTime},
};

use sha2::{Digest, Sha256};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{GetLastError, ERROR_CANCELLED},
        UI::{
            Shell::{ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW},
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
};

use serde_json::Value;
use ureq::{http::StatusCode, Agent};

const LATEST: &str = "https://api.github.com/repos/x404-cpu/RJ-connect/releases/latest";
const RELEASES: &str = "https://github.com/x404-cpu/RJ-connect/releases/download";
const MAX_INSTALLER_SIZE: u64 = 512 * 1024 * 1024;
const CURRENT: &str = env!("CARGO_PKG_VERSION");

struct Release {
    version: String,
    filename: String,
    url: String,
    sha256: String,
    size: u64,
}

fn version_number(text: &str) -> Result<[u32; 3], String> {
    const INVALID: &str = "版本号格式无效，需要三段数字。";
    let mut parts = text.split('.');
    let mut number = [0; 3];
    for part in &mut number {
        let digits = parts.next().ok_or(INVALID)?;
        if !digits.bytes().all(|b| b.is_ascii_digit())
            || digits.len() > 1 && digits.starts_with('0')
        {
            return Err(INVALID.into());
        }
        *part = digits.parse().map_err(|_| INVALID)?;
    }
    if parts.next().is_some() {
        return Err(INVALID.into());
    }
    Ok(number)
}

// Strictly match the packaged x64 installer, never an arbitrary attachment or
// an absolute URL from release notes. Refuse metadata lacking GitHub's digest.
fn parse_release(data: &Value, current: &str) -> Result<Option<Release>, String> {
    if data["draft"].as_bool().ok_or("无法读取发布状态。")?
        || data["prerelease"].as_bool().ok_or("无法读取正式版状态。")?
    {
        return Ok(None);
    }
    let tag = data["tag_name"].as_str().ok_or("缺少版本标签。")?;
    let version = tag.strip_prefix('v').unwrap_or(tag);
    if version_number(version)? <= version_number(current)? {
        return Ok(None);
    }
    let filename = format!("RuijieConnect-Setup-x64-{version}.exe");
    let url = format!("{RELEASES}/{tag}/{filename}");
    let assets = data["assets"].as_array().ok_or("缺少发布附件。")?;
    let asset = assets
        .iter()
        .find(|asset| asset["name"].as_str() == Some(&filename))
        .ok_or("新版尚未提供 Windows x64 安装包。")?;
    if asset["state"] != "uploaded" || asset["browser_download_url"].as_str() != Some(&url) {
        return Err("安装包地址或发布状态异常，已停止更新。".into());
    }
    let size = asset["size"]
        .as_u64()
        .filter(|n| (1..=MAX_INSTALLER_SIZE).contains(n))
        .ok_or("安装包大小异常，已停止更新。")?;
    let sha256 = asset["digest"]
        .as_str()
        .and_then(|text| text.strip_prefix("sha256:"))
        .filter(|hex| hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("GitHub 未提供有效的 SHA-256 校验值，已停止更新。")?;
    Ok(Some(Release {
        version: version.to_owned(),
        filename,
        url,
        sha256: sha256.to_ascii_lowercase(),
        size,
    }))
}

fn agent(seconds: u64) -> Agent {
    Agent::config_builder()
        .user_agent(concat!("RuijieConnect/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(8)))
        .timeout_recv_response(Some(Duration::from_secs(12)))
        .timeout_global(Some(Duration::from_secs(seconds)))
        .build()
        .into()
}

fn latest() -> Result<Option<Release>, String> {
    let mut response = agent(15)
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|_| "无法连接 GitHub，请检查网络或代理设置。")?;
    match response.status() {
        StatusCode::NOT_FOUND => return Ok(None), // No public release yet.
        StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS => {
            return Err("GitHub 暂时限制了检查请求，请稍后重试。".into());
        }
        StatusCode::OK => (),
        _ => return Err("GitHub 未返回正式版本信息，请稍后重试。".into()),
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(2 * 1024 * 1024)
        .read_to_vec()
        .map_err(|_| "读取 GitHub 版本信息失败。")?;
    let data: Value = serde_json::from_slice(&bytes).map_err(|_| "GitHub 版本信息格式无效。")?;
    parse_release(&data, CURRENT)
}

pub fn check() -> Result<Option<String>, String> {
    Ok(latest()?.map(|release| release.version))
}

// GitHub's canonical asset URL redirects to a short-lived signed CDN URL.
// Validate every hop before connecting, including the full authority (no
// userinfo, nonstandard ports, host suffixes or HTTP downgrade).
fn github_asset_url(url: &str) -> bool {
    let Ok(uri) = url.parse::<ureq::http::Uri>() else {
        return false;
    };
    uri.scheme_str() == Some("https")
        && matches!(
            uri.authority().map(|a| a.as_str()),
            Some(
                "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
                    | "github-releases.githubusercontent.com"
            )
        )
}

fn download(release: &Release) -> Result<impl Read, String> {
    let client = agent(180);
    let mut url = release.url.clone();
    for _ in 0..4 {
        let response = client
            .get(&url)
            .header("Accept", "application/octet-stream")
            .header("Accept-Encoding", "identity")
            .call()
            .map_err(|_| "下载更新失败，请检查网络后重试。")?;
        if response.status() == StatusCode::OK {
            return Ok(response.into_body().into_reader());
        }
        if !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
            return Err("GitHub 未提供安装包，请稍后重试。".into());
        }
        url = response
            .headers()
            .get("location")
            .and_then(|value| value.to_str().ok())
            .filter(|url| github_asset_url(url))
            .ok_or("下载被重定向至未授权地址，已停止更新。")?
            .to_owned();
    }
    Err("下载重定向次数过多，已停止更新。".into())
}

// Create a fresh local directory and never reuse or overwrite a previous file.
fn staging_dir() -> Result<PathBuf, String> {
    let root = env::temp_dir();
    if !root.is_absolute()
        || !matches!(root.components().next(),
        Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
    {
        return Err("更新需要本地临时目录。".into());
    }
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(|_| "系统时间异常。")?
        .as_nanos();
    let dir = root.join(format!("RuijieConnect-{}-{stamp}", process::id()));
    fs::create_dir(&dir).map_err(|_| "无法创建更新临时目录。")?;
    Ok(dir)
}

fn verified_file(release: &Release, source: impl Read, path: &Path) -> Result<File, String> {
    let mut writer = OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(path)
        .map_err(|_| "无法创建安装文件。")?;
    let copied = io::copy(&mut source.take(release.size + 1), &mut writer)
        .map_err(|_| "下载或保存安装包失败。")?;
    if copied != release.size {
        return Err("安装包大小与 GitHub 发布记录不符，已停止更新。".into());
    }
    writer
        .sync_all()
        .map_err(|_| "保存安装包失败，请检查磁盘空间。")?;
    drop(writer);

    // Verify the on-disk file and deny writes and deletion through launch.
    const FILE_SHARE_READ: u32 = 1;
    let mut file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
        .map_err(|_| "无法打开安装包进行校验。")?;
    let mut hash = Sha256::new();
    let read = io::copy(&mut (&mut file).take(release.size + 1), &mut hash)
        .map_err(|_| "读取安装包失败。")?;
    if read != release.size || format!("{:x}", hash.finalize()) != release.sha256 {
        return Err("安装包 SHA-256 校验失败，已停止更新。".into());
    }
    Ok(file)
}

fn launch(path: &Path) -> Result<(), String> {
    let file: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut params = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("runas"),
        lpFile: file.as_ptr(),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    // SAFETY: the path lives through the synchronous launch. Windows receives
    // only the verified executable's absolute path and a fixed verb, no shell
    // command string and no interpolated arguments.
    if unsafe { ShellExecuteExW(&mut params) } != 0 {
        Ok(())
    } else if unsafe { GetLastError() } == ERROR_CANCELLED {
        Err("已取消安装更新。".into())
    } else {
        Err("Windows 无法启动更新安装程序。".into())
    }
}

/// Called only after the user has explicitly accepted this exact version.
pub fn install(version: &str) -> Result<(), String> {
    if version_number(version)? <= version_number(CURRENT)? {
        return Err("该版本不高于当前版本。".into());
    }
    let release = latest()?
        .filter(|release| release.version == version)
        .ok_or("发布版本已变化，请重新检查更新。")?;
    let source = download(&release)?;
    let dir = staging_dir()?;
    let path = dir.join(&release.filename);
    let result = verified_file(&release, source, &path).and_then(|_locked| launch(&path));
    if result.is_err() {
        let _ = fs::remove_file(&path);
        let _ = fs::remove_dir(dir);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Value {
        let filename = "RuijieConnect-Setup-x64-0.10.0.exe";
        json!({
            "draft": false, "prerelease": false, "tag_name":"v0.10.0",
            "assets": [{
                "name": filename, "state": "uploaded", "size": 345,
                "browser_download_url": format!("{RELEASES}/v0.10.0/{filename}"),
                "digest": format!("sha256:{}", "a".repeat(64))
            }]
        })
    }

    #[test]
    fn offer_only_newer_stable_numeric_releases() {
        let mut data = sample();
        let release = parse_release(&data, "0.9.0").unwrap().unwrap();
        assert_eq!(release.version, "0.10.0");
        assert_eq!(release.size, 345);
        assert!(release.url.ends_with(&release.filename));
        assert_eq!(release.sha256, "a".repeat(64));
        for current in ["0.10.0", "1.0.0"] {
            assert!(parse_release(&data, current).unwrap().is_none());
        }
        data["draft"] = json!(true);
        assert!(parse_release(&data, "0.9.0").unwrap().is_none());
        data["draft"] = json!(false);
        data["prerelease"] = json!(true);
        assert!(parse_release(&data, "0.9.0").unwrap().is_none());
    }

    #[test]
    fn reject_malformed_or_ambiguous_tags() {
        for tag in [
            "1.2",
            "v0.1.1",
            "0.2.3.4",
            "0.2.3-beta",
            "1.0.00",
            "+1.2.3",
            "1.2.3/../x",
            "1.2.4294967296",
        ] {
            assert!(version_number(tag).is_err());
        }
    }

    #[test]
    fn reject_wrong_asset_or_missing_digest() {
        for (field, value) in [
            ("name", json!("other.exe")),
            ("state", json!("new")),
            ("size", json!(MAX_INSTALLER_SIZE + 1)),
            (
                "browser_download_url",
                json!("https://github.com/other/repo/file.exe"),
            ),
            ("digest", Value::Null),
            ("digest", json!("sha256:abcd")),
            ("digest", json!(format!("sha256:{}", "z".repeat(64)))),
        ] {
            let mut data = sample();
            data["assets"][0][field] = value;
            assert!(parse_release(&data, "0.1.0").is_err());
        }
    }

    #[test]
    fn redirects_allow_only_github_https_asset_hosts() {
        assert!(github_asset_url("https://release-assets.githubusercontent.com/github-production-release-asset/test?token=a%2Fb"));
        for url in [
            "http://release-assets.githubusercontent.com/untrusted",
            "https://release-assets.githubusercontent.com.invalid/asset",
            "https://release-assets.githubusercontent.com@other.invalid/asset",
            "https://other.invalid@objects.githubusercontent.com/asset",
            "https://objects.githubusercontent.com:8443/asset",
            "file:///example.exe",
        ] {
            assert!(!github_asset_url(url));
        }
    }

    #[test]
    fn verify_on_disk_bytes_and_hold_read_only_until_launch() {
        let mut release = parse_release(&sample(), "0.1.0").unwrap().unwrap();
        release.size = 3;
        release.sha256 = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into();
        let dir = staging_dir().unwrap();
        let path = dir.join("test.bin");
        for data in [b"ab".as_slice(), b"abcd", b"xyz"] {
            assert!(verified_file(&release, data, &path).is_err());
            fs::remove_file(&path).unwrap();
        }
        let locked = verified_file(&release, b"abc".as_slice(), &path).unwrap();
        assert!(OpenOptions::new().write(true).open(&path).is_err());
        assert!(fs::remove_file(&path).is_err());
        drop(locked);
        assert!(verified_file(&release, b"abc".as_slice(), &path).is_err());
        fs::remove_file(&path).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn reject_downgrades_and_bad_versions_before_network_access() {
        assert!(install("0.0.0").is_err());
        assert!(install("1.2.3/setup").is_err());
        assert!(install(CURRENT).is_err());
    }

    #[test]
    #[ignore = "仅手动请求 GitHub 正式版接口，不下载或运行安装包"]
    fn check_live_release_metadata() {
        let version = check().expect("检查更新失败");
        if let Some(version) = version {
            assert!(version_number(&version).unwrap() > version_number(CURRENT).unwrap());
        }
    }
}
