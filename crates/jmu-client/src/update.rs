use std::time::Duration;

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
    #[ignore = "仅手动请求 GitHub 正式版接口，不下载或运行安装包"]
    fn check_live_release_metadata() {
        let version = check().expect("检查更新失败");
        if let Some(version) = version {
            assert!(version_number(&version).unwrap() > version_number(CURRENT).unwrap());
        }
    }
}
