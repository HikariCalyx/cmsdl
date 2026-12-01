//! Backup manifest mirror (`--use-backup`).
//!
//! The official launcher manifest endpoints can be unavailable (or a build can
//! disappear from them). Published manifests are mirrored at
//! [`BACKUP_BASE_URL`] using the layout
//! `manifests/<region>/<build>/<manifest file>`. Only the manifest itself comes
//! from the mirror: file downloads still use the URLs recorded inside it.

use std::io::Read;

use anyhow::{anyhow, bail, Context, Result};

use crate::cli::Region;
use crate::tms::ProductInfo;

/// Base URL of the backup manifest mirror.
pub const BACKUP_BASE_URL: &str = "https://hikaricalyx.github.io/cmsdl_manifest/";

/// Name of the manifest file published for `region` on the mirror.
pub fn manifest_file_name(region: Region) -> Result<&'static str> {
    match region {
        Region::Cms | Region::CmsCw => Ok("client_all_files_list.dat"),
        Region::Tms | Region::TmsQa => Ok("productInfo.json"),
        Region::Manual => bail!("--use-backup is not supported for region 'manual'"),
    }
}

/// URL of the backup manifest for `build`.
pub fn manifest_url(region: Region, build: u32) -> Result<String> {
    Ok(format!(
        "{BACKUP_BASE_URL}manifests/{}/{build}/{}",
        region.code(),
        manifest_file_name(region)?
    ))
}

/// Fetch the CMS/CMS CW `client_all_files_list.dat` from the backup mirror.
pub fn fetch_client_file_list(
    region: Region,
    build: u32,
    allow_insecure: bool,
    proxy: Option<&str>,
) -> Result<String> {
    let url = manifest_url(region, build)?;
    let agent = crate::net::agent(allow_insecure, proxy);
    let bytes = http_get_bytes(&agent, &url)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Fetch and parse the TMS/TMS QA `productInfo.json` from the backup mirror.
pub fn fetch_product_info(
    region: Region,
    build: u32,
    allow_insecure: bool,
    proxy: Option<&str>,
) -> Result<ProductInfo> {
    let url = manifest_url(region, build)?;
    let agent = crate::net::agent(allow_insecure, proxy);
    let bytes = http_get_bytes(&agent, &url)?;
    serde_json::from_slice(&bytes)
        .with_context(|| format!("failed to parse backup manifest {url}"))
}

/// Perform a GET request, retrying transient transport/read failures.
///
/// An HTTP error status is not retried: a missing build on the mirror is
/// reported immediately instead of being retried ten times.
fn http_get_bytes(agent: &ureq::Agent, url: &str) -> Result<Vec<u8>> {
    const GET_RETRIES: usize = 10;

    let mut last_err: Option<anyhow::Error> = None;

    for _ in 0..=GET_RETRIES {
        match agent.get(url).call() {
            Ok(resp) => {
                let mut buf = Vec::new();
                match resp.into_reader().read_to_end(&mut buf) {
                    Ok(_) => return Ok(buf),
                    Err(e) => last_err = Some(e.into()),
                }
            }
            Err(ureq::Error::Status(code, _)) => {
                bail!("backup manifest is not available (HTTP {code}): {url}");
            }
            Err(e) => last_err = Some(e.into()),
        }
    }

    Err(last_err.unwrap_or_else(|| anyhow!("no attempts made")))
        .with_context(|| format!("failed to download backup manifest {url}"))
}

#[cfg(test)]
mod tests {
    use super::{manifest_file_name, manifest_url, BACKUP_BASE_URL};
    use crate::cli::Region;

    #[test]
    fn builds_backup_manifest_urls() {
        assert_eq!(
            manifest_url(Region::Cms, 1256).unwrap(),
            "https://hikaricalyx.github.io/cmsdl_manifest/manifests/cms/1256/client_all_files_list.dat"
        );
        assert_eq!(
            manifest_url(Region::CmsCw, 1266).unwrap(),
            "https://hikaricalyx.github.io/cmsdl_manifest/manifests/cms_cw/1266/client_all_files_list.dat"
        );
        assert_eq!(
            manifest_url(Region::Tms, 286).unwrap(),
            "https://hikaricalyx.github.io/cmsdl_manifest/manifests/tms/286/productInfo.json"
        );
        assert_eq!(
            manifest_url(Region::TmsQa, 287).unwrap(),
            "https://hikaricalyx.github.io/cmsdl_manifest/manifests/tms_qa/287/productInfo.json"
        );
        assert!(BACKUP_BASE_URL.ends_with('/'));
    }

    #[test]
    fn rejects_manual_region() {
        assert!(manifest_file_name(Region::Manual).is_err());
        assert!(manifest_url(Region::Manual, 1).is_err());
    }
}
