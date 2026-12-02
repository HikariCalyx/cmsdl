//! Backup manifest mirrors (`--use-backup`).
//!
//! Manifests are mirrored in the `HikariCalyx/cmsdl_manifest` repository on
//! both GitHub and Gitee, using the layout
//! `manifests/<region>/<build>/<manifest file>`. Manifest contents are fetched
//! from the raw file URLs (GitHub first, Gitee as a fallback), and the set of
//! mirrored builds is the union of the branches listed by each repository's
//! tree API.
//!
//! Only the manifest comes from the mirrors: client files are downloaded from
//! the URLs recorded inside it. Set `GITHUB_TOKEN`/`GH_TOKEN` and/or
//! `GITEE_TOKEN` to raise the respective API rate limits.

use std::io::Read;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};

use crate::cli::Region;
use crate::tms::ProductInfo;

/// Connection timeout for mirror requests (kept short so a blocked mirror
/// falls through to the next one quickly).
const MIRROR_CONNECT_TIMEOUT: Duration = Duration::from_secs(8);

/// Read timeout for mirror requests. Manifests are at most a few hundred KiB.
const MIRROR_READ_TIMEOUT: Duration = Duration::from_secs(20);

/// A manifest repository mirror.
struct Mirror {
    /// Human-readable name used in diagnostics.
    label: &'static str,
    /// Raw file base URL (ends with `/`).
    raw_base: &'static str,
    /// Tree API URL listing every file in the repository.
    tree_api: &'static str,
    /// Environment variables that may hold an API token.
    token_env: &'static [&'static str],
    /// Gitee expects the token as an `access_token` query parameter, while
    /// GitHub uses an `Authorization` header.
    token_as_query: bool,
}

const MIRRORS: [Mirror; 2] = [
    Mirror {
        label: "GitHub",
        raw_base: "https://raw.githubusercontent.com/HikariCalyx/cmsdl_manifest/main/",
        tree_api: "https://api.github.com/repos/HikariCalyx/cmsdl_manifest/git/trees/main?recursive=1",
        token_env: &["GITHUB_TOKEN", "GH_TOKEN"],
        token_as_query: false,
    },
    Mirror {
        label: "Gitee",
        raw_base: "https://gitee.com/HikariCalyx/cmsdl_manifest/raw/main/",
        tree_api: "https://gitee.com/api/v5/repos/HikariCalyx/cmsdl_manifest/git/trees/main?recursive=1",
        token_env: &["GITEE_TOKEN"],
        token_as_query: true,
    },
];

/// Name of the manifest file published for `region` on the mirrors.
pub fn manifest_file_name(region: Region) -> Result<&'static str> {
    match region {
        Region::Cms | Region::CmsCw => Ok(crate::cms::CLIENT_FILE_LIST_FILE_NAME),
        Region::Tms | Region::TmsQa => Ok("productInfo.json"),
        Region::Manual => bail!("--use-backup is not supported for region 'manual'"),
    }
}

/// Raw manifest URLs for `build`, one per mirror (in fallback order).
fn mirror_manifest_urls(region: Region, build: u32) -> Result<Vec<(&'static str, String)>> {
    let file_name = manifest_file_name(region)?;
    Ok(MIRRORS
        .iter()
        .map(|mirror| {
            (
                mirror.label,
                format!(
                    "{}manifests/{}/{build}/{file_name}",
                    mirror.raw_base,
                    region.code()
                ),
            )
        })
        .collect())
}

/// List the builds mirrored for `region`, in ascending order.
///
/// The result is the union of the builds found on every mirror. A mirror that
/// cannot be queried is skipped with a warning; an error is returned only when
/// no mirror could be queried at all.
pub fn available_builds(
    region: Region,
    allow_insecure: bool,
    proxy: Option<&str>,
) -> Result<Vec<u32>> {
    let mut builds = Vec::new();
    let mut errors = Vec::new();

    for mirror in &MIRRORS {
        match fetch_tree(mirror, allow_insecure, proxy)
            .and_then(|body| parse_tree_builds(&body, region))
        {
            Ok(mut found) => builds.append(&mut found),
            Err(e) => {
                crate::diagln!("warning: cannot query the {} mirror: {e:#}", mirror.label);
                errors.push(format!("{}: {e:#}", mirror.label));
            }
        }
    }

    if builds.is_empty() && !errors.is_empty() {
        bail!(
            "failed to query the backup manifest mirrors ({})",
            errors.join("; ")
        );
    }

    builds.sort_unstable();
    builds.dedup();
    Ok(builds)
}

/// Return the newest mirrored build for `region`, if any.
pub fn latest_build(
    region: Region,
    allow_insecure: bool,
    proxy: Option<&str>,
) -> Result<Option<u32>> {
    Ok(available_builds(region, allow_insecure, proxy)?.last().copied())
}

/// Fetch the CMS/CMS CW `client_all_files_list.dat` from the mirrors.
pub fn fetch_client_file_list(
    region: Region,
    build: u32,
    allow_insecure: bool,
    proxy: Option<&str>,
) -> Result<String> {
    let bytes = fetch_manifest_bytes(region, build, allow_insecure, proxy)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Fetch and parse the TMS/TMS QA `productInfo.json` from the mirrors.
pub fn fetch_product_info(
    region: Region,
    build: u32,
    allow_insecure: bool,
    proxy: Option<&str>,
) -> Result<ProductInfo> {
    let bytes = fetch_manifest_bytes(region, build, allow_insecure, proxy)?;
    serde_json::from_slice(&bytes).with_context(|| {
        format!(
            "failed to parse the backup manifest for build {build} (region '{}')",
            region.code()
        )
    })
}

/// Download a manifest from the first mirror that serves it.
fn fetch_manifest_bytes(
    region: Region,
    build: u32,
    allow_insecure: bool,
    proxy: Option<&str>,
) -> Result<Vec<u8>> {
    let agent = mirror_agent(allow_insecure, proxy);
    let mut errors = Vec::new();

    for (label, url) in mirror_manifest_urls(region, build)? {
        match http_get_bytes(&agent, &url) {
            Ok(bytes) => return Ok(bytes),
            Err(e) => {
                crate::diagln!("warning: {label} mirror has no manifest for build {build}: {e:#}");
                errors.push(format!("{label}: {e:#}"));
            }
        }
    }

    bail!(
        "backup manifest for build {build} is unavailable from all mirrors ({})",
        errors.join("; ")
    )
}

/// Build an agent with the mirror timeouts applied.
fn mirror_agent(allow_insecure: bool, proxy: Option<&str>) -> ureq::Agent {
    crate::net::agent_builder(allow_insecure, proxy)
        .timeout_connect(MIRROR_CONNECT_TIMEOUT)
        .timeout_read(MIRROR_READ_TIMEOUT)
        .build()
}

/// Perform a GET request, retrying transient transport/read failures once.
///
/// An HTTP error status is not retried: a missing build on the mirror is
/// reported immediately so the next mirror can be tried.
fn http_get_bytes(agent: &ureq::Agent, url: &str) -> Result<Vec<u8>> {
    const RETRIES: usize = 1;

    let mut last_err: Option<anyhow::Error> = None;

    for _ in 0..=RETRIES {
        match agent.get(url).call() {
            Ok(resp) => {
                let mut buf = Vec::new();
                match resp.into_reader().read_to_end(&mut buf) {
                    Ok(_) => return Ok(buf),
                    Err(e) => last_err = Some(e.into()),
                }
            }
            Err(ureq::Error::Status(code, _)) => bail!("HTTP {code}: {url}"),
            Err(e) => last_err = Some(e.into()),
        }
    }

    Err(last_err.unwrap_or_else(|| anyhow!("no attempts made")))
        .with_context(|| format!("failed to download {url}"))
}

/// Query a mirror's tree API and return the raw JSON body.
fn fetch_tree(mirror: &Mirror, allow_insecure: bool, proxy: Option<&str>) -> Result<String> {
    const RETRIES: usize = 1;

    let agent = mirror_agent(allow_insecure, proxy);
    let token = mirror_token(mirror);
    let url = tree_url(mirror, token.as_deref());
    let mut last_err: Option<anyhow::Error> = None;

    for _ in 0..=RETRIES {
        let mut request = agent
            .get(&url)
            .set("Accept", "application/vnd.github+json")
            .set("X-GitHub-Api-Version", "2022-11-28")
            .set("User-Agent", concat!("cmsdl/", env!("CARGO_PKG_VERSION")));

        if let (Some(token), false) = (token.as_deref(), mirror.token_as_query) {
            request = request.set("Authorization", &format!("Bearer {token}"));
        }

        match request.call() {
            Ok(resp) => {
                let mut body = String::new();
                match resp.into_reader().read_to_string(&mut body) {
                    Ok(_) => return Ok(body),
                    Err(e) => last_err = Some(e.into()),
                }
            }
            Err(ureq::Error::Status(code, resp)) => {
                let rate_limited = code == 429
                    || resp
                        .header("x-ratelimit-remaining")
                        .is_some_and(|value| value == "0");
                let detail = api_error_detail(resp.into_string().unwrap_or_default());
                let hint = if rate_limited || code == 403 {
                    format!(
                        " (set {} to raise the rate limit)",
                        mirror.token_env.join(" or ")
                    )
                } else {
                    String::new()
                };
                if detail.is_empty() {
                    bail!("{} API request failed (HTTP {code}){hint}", mirror.label);
                }
                bail!(
                    "{} API request failed (HTTP {code}){hint}: {detail}",
                    mirror.label
                );
            }
            Err(e) => last_err = Some(e.into()),
        }
    }

    Err(last_err.unwrap_or_else(|| anyhow!("no attempts made")))
        .with_context(|| format!("failed to query the {} mirror", mirror.label))
}

/// Tree API URL, adding Gitee's `access_token` query parameter when needed.
fn tree_url(mirror: &Mirror, token: Option<&str>) -> String {
    match (token, mirror.token_as_query) {
        (Some(token), true) => {
            let separator = if mirror.tree_api.contains('?') { '&' } else { '?' };
            format!("{}{separator}access_token={token}", mirror.tree_api)
        }
        _ => mirror.tree_api.to_owned(),
    }
}

/// Read an API token for `mirror` from the environment, if configured.
fn mirror_token(mirror: &Mirror) -> Option<String> {
    mirror
        .token_env
        .iter()
        .find_map(|name| std::env::var(name).ok())
        .map(|token| token.trim().to_owned())
        .filter(|token| !token.is_empty())
}

/// Reduce an API error body to a single-line message.
fn api_error_detail(body: String) -> String {
    let trimmed = body.trim();
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if let Some(message) = value.get("message").and_then(|message| message.as_str()) {
            return message.trim().to_owned();
        }
    }
    let mut detail = trimmed.replace(['\r', '\n'], " ");
    detail.truncate(240);
    detail
}

#[derive(serde::Deserialize)]
struct TreeResponse {
    #[serde(default)]
    truncated: bool,
    tree: Vec<TreeEntry>,
}

#[derive(serde::Deserialize)]
struct TreeEntry {
    path: String,
    #[serde(rename = "type")]
    kind: String,
}

/// Extract the mirrored build numbers for `region` from a tree API response.
fn parse_tree_builds(body: &str, region: Region) -> Result<Vec<u32>> {
    let file_name = manifest_file_name(region)?;
    let response: TreeResponse =
        serde_json::from_str(body).context("failed to parse the tree API response")?;
    if response.truncated {
        bail!("the tree API listing is truncated; cannot determine which builds are mirrored");
    }

    let prefix = format!("manifests/{}/", region.code());
    let mut builds: Vec<u32> = response
        .tree
        .iter()
        .filter(|entry| entry.kind == "blob")
        .filter_map(|entry| {
            let rest = entry.path.strip_prefix(&prefix)?;
            let (build, file) = rest.split_once('/')?;
            if file != file_name {
                return None;
            }
            build.parse().ok()
        })
        .collect();
    builds.sort_unstable();
    builds.dedup();
    Ok(builds)
}

#[cfg(test)]
mod tests {
    use super::{manifest_file_name, mirror_manifest_urls, parse_tree_builds, tree_url, MIRRORS};
    use crate::cli::Region;

    #[test]
    fn builds_manifest_urls_for_both_mirrors() {
        let urls = mirror_manifest_urls(Region::Cms, 1256).unwrap();
        assert_eq!(urls.len(), 2);
        assert_eq!(urls[0].0, "GitHub");
        assert_eq!(
            urls[0].1,
            "https://raw.githubusercontent.com/HikariCalyx/cmsdl_manifest/main/manifests/cms/1256/client_all_files_list.dat"
        );
        assert_eq!(urls[1].0, "Gitee");
        assert_eq!(
            urls[1].1,
            "https://gitee.com/HikariCalyx/cmsdl_manifest/raw/main/manifests/cms/1256/client_all_files_list.dat"
        );

        let tms = mirror_manifest_urls(Region::Tms, 284).unwrap();
        assert!(tms[0].1.ends_with("/manifests/tms/284/productInfo.json"));
        assert!(tms[1].1.ends_with("/manifests/tms/284/productInfo.json"));
    }

    #[test]
    fn rejects_manual_region() {
        assert!(manifest_file_name(Region::Manual).is_err());
        assert!(mirror_manifest_urls(Region::Manual, 1).is_err());
    }

    #[test]
    fn attaches_gitee_token_as_query_parameter() {
        let gitee = MIRRORS.iter().find(|mirror| mirror.label == "Gitee").unwrap();
        let url = tree_url(gitee, Some("abc"));
        assert!(url.contains("access_token=abc"));

        let github = MIRRORS.iter().find(|mirror| mirror.label == "GitHub").unwrap();
        assert_eq!(tree_url(github, Some("abc")), github.tree_api);
    }

    const TREE: &str = r#"{
        "truncated": false,
        "tree": [
            {"path": "README.md", "type": "blob"},
            {"path": "manifests/cms", "type": "tree"},
            {"path": "manifests/cms/1020/client_all_files_list.dat", "type": "blob"},
            {"path": "manifests/cms/1210/client_all_files_list.dat", "type": "blob"},
            {"path": "manifests/cms/1210/extra.txt", "type": "blob"},
            {"path": "manifests/cms_cw/1266/client_all_files_list.dat", "type": "blob"},
            {"path": "manifests/tms/284/productInfo.json", "type": "blob"},
            {"path": "manifests/tms/not-a-build/productInfo.json", "type": "blob"}
        ]
    }"#;

    #[test]
    fn parses_available_builds_per_region() {
        assert_eq!(parse_tree_builds(TREE, Region::Cms).unwrap(), vec![1020, 1210]);
        assert_eq!(parse_tree_builds(TREE, Region::CmsCw).unwrap(), vec![1266]);
        assert_eq!(parse_tree_builds(TREE, Region::Tms).unwrap(), vec![284]);
        assert!(parse_tree_builds(TREE, Region::TmsQa).unwrap().is_empty());
    }

    #[test]
    fn rejects_truncated_tree() {
        let body = r#"{"truncated": true, "tree": []}"#;
        assert!(parse_tree_builds(body, Region::Cms).is_err());
    }
}
