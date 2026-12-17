//! CMS (China mainland region) specific control-file logic.
//!
//! The launcher control file (`v3ctrl.xml`) stores several "md5key" values
//! that are RSA-encrypted with the matching private key. They can be recovered
//! by applying the public RSA operation (`m = c^e mod n`) and stripping the
//! PKCS#1 v1.5 padding. The challenge key used by the launcher is built from
//! the first half of the decrypted `client` key and the second half of the
//! decrypted `server-let` key.

use anyhow::{anyhow, bail, Context, Result};
use base64::Engine;
use chrono::{FixedOffset, Utc};
use indicatif::{MultiProgress, ProgressBar, ProgressDrawTarget, ProgressStyle};
use md5::{Digest, Md5};
use rsa::pkcs8::DecodePublicKey;
use rsa::traits::PublicKeyParts;
use rsa::{BigUint, RsaPublicKey};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use crate::cli::Region;
use crate::plog;

/// Number of files downloaded concurrently.
const PARALLEL_FILES: usize = 10;

/// Maximum number of segments (threads) used per file.
const SEGMENTS_PER_FILE: usize = 5;

/// Smallest segment size; files smaller than this are downloaded single-threaded.
const MIN_SEGMENT_SIZE: u64 = 1 << 20; // 1 MiB

/// If no data arrives on a connection for this long, the read fails and the
/// download is treated as stalled, triggering a re-signed resume.
const STALL_TIMEOUT: Duration = Duration::from_secs(10);

/// Timeout for establishing a connection (and resolving DNS).
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// Timeout for small metadata/control requests (patch metadata, control file,
/// `FileList.dat` sizing). These endpoints serve small, static files, so a
/// stalled connection is treated as a transient failure and retried by
/// [`http_get_text`] rather than being allowed to hang indefinitely.
const METADATA_TIMEOUT: Duration = Duration::from_secs(5);

/// Timeout for the optional display-version (`view`) lookup. It is cosmetic and
/// only attempted once, so a blocked endpoint never stalls a check.
const VIEW_LOOKUP_TIMEOUT: Duration = Duration::from_secs(5);

/// Maximum number of consecutive stalls (with no bytes received) tolerated for a
/// single segment before it is reported as failed. The counter resets whenever
/// any progress is made, so flaky-but-advancing connections keep going.
const MAX_STALL_RETRIES: usize = 30;

/// Pause before re-signing the URL and resuming after a stall.
const RESUME_BACKOFF: Duration = Duration::from_millis(500);

/// URL of the CMS launcher control file.
const CTRL_XML_URL: &str = "https://downloader.dorado.sdo.com/v3launcher/5/v3ctrl.xml";

/// URL of the CMS patch metadata file (`ver2.dat`), a JSON document listing
/// every published incremental patch. It is served without any signing.
const PATCH_DATA_URL: &str =
    "https://v3launcher.jijiagames.com/v3launcher/build/ver2data/5/8848/-1/ver2.dat";

/// Host serving the signed client download files.
const DOWNLOAD_HOST: &str = "https://mxdver0.jijiagames.com";

/// Portion of the client-file-list path that precedes the build number.
const CLIENT_FILE_LIST_PATH_PREFIX: &str = "/v3client/build/5/8848/apppc/";

/// Portion of the client-file-list path that follows the build number.
const CLIENT_FILE_LIST_PATH_SUFFIX: &str = "/client_all_files_list.dat";

/// File name of a published client file list (without its directory).
pub(crate) const CLIENT_FILE_LIST_FILE_NAME: &str = "client_all_files_list.dat";

/// Build number to start the exhaustive search from when neither a persisted
/// value nor the launcher's initial number is available.
const DEFAULT_CLIENT_NUMBER: u32 = 881;

/// Unsigned launcher file list whose header records the current build number.
/// Used to seed the exhaustive search the first time, before any value has been
/// persisted to [`LAST_CLIENT_VERSION_FILE`].
const INITIAL_CLIENT_LIST_URL: &str =
    "https://v3launcher.jijiagames.com/v3launcher/build/5/8848/client-all-files-list/client_all_files_list.dat";

/// Number of build numbers to probe past the last known version when searching
/// for the newest one. A fixed window (rather than stopping at the first gap)
/// tolerates missing intermediate builds.
const SEARCH_WINDOW: u32 = 160;

/// Number of concurrent threads used to probe the search window.
const PARALLEL_PROBES: usize = 16;

/// Name of the file used to remember the highest build number found, so the
/// next exhaustive search can resume from there instead of from the default.
const LAST_CLIENT_VERSION_FILE: &str = "last_client_version.ini";

// ── Build selection ─────────────────────────────────────────────────────────

/// Which full-client build to download.
///
/// Parsed from the `--build` command-line option: either the literal `default`
/// or a numeric build number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildSelection {
    /// The build advertised by the launcher's initial file list
    /// ([`CmsConfig::initial_client_list_url`]).
    Default,
    /// A specific build number, fetched directly.
    Specific(u32),
}

impl std::str::FromStr for BuildSelection {
    type Err = String;

    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        let value = value.trim();
        if value.eq_ignore_ascii_case("default") {
            Ok(Self::Default)
        } else {
            value.parse::<u32>().map(Self::Specific).map_err(|_| {
                format!("invalid build '{value}': expected a build number or 'default'")
            })
        }
    }
}

impl std::fmt::Display for BuildSelection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Default => f.write_str("default"),
            Self::Specific(number) => write!(f, "{number}"),
        }
    }
}

/// Build the client-file-list path (relative to the download host) for a given
/// build number, e.g. `/v3client/build/5/8848/apppc/1020/client_all_files_list.dat`.
fn client_file_list_path(number: u32) -> String {
    let cfg = config();
    format!("{}{number}{}", cfg.client_file_list_path_prefix, cfg.client_file_list_path_suffix)
}

// ── Per-region configuration ────────────────────────────────────────────────

/// Region-specific URLs and parameters for the CMS/CDN API.
///
/// Two instances are defined: [`CMS_CONFIG`] (mainland) and
/// [`crate::cms_cw::CW_CONFIG`] (classic/alternative).
#[derive(Clone, Debug)]
pub(crate) struct CmsConfig {
    pub ctrl_xml_url: &'static str,
    pub patch_data_url: &'static str,
    pub download_host: &'static str,
    pub client_file_list_path_prefix: &'static str,
    pub client_file_list_path_suffix: &'static str,
    pub default_client_number: u32,
    pub initial_client_list_url: &'static str,
    pub last_client_version_file: &'static str,
    /// INI section name for the persisted build number (e.g. `"CMS"`, `"CMS_CW"`).
    pub last_client_version_section: &'static str,
    /// Client data directory name (e.g. `"mxd"`, `"mxdclassic"`).
    pub data_dir: &'static str,
    /// Name of the WZ/data subdirectory under `data_dir`
    /// (e.g. `"Data"` for CMS, `"Maplestory_Classic_Data"` for CMS CW).
    pub data_subdir: &'static str,
    /// Human-readable region label for GUI display (e.g. `"CMS"`, `"CMS CW"`).
    pub region_label: &'static str,
    /// Product ID used in the obfuscated file name (e.g. `"5"`, `"791001093"`).
    pub product_id: &'static str,
    /// Zone tag used in `LocalVersion3.xml` (e.g. `"zone5_8848_v3"`, `"zone791001093_8859_v3"`).
    pub zone_tag: &'static str,
}

/// Shared CMS configuration (mainland region).
pub(crate) const CMS_CONFIG: CmsConfig = CmsConfig {
    ctrl_xml_url: CTRL_XML_URL,
    patch_data_url: PATCH_DATA_URL,
    download_host: DOWNLOAD_HOST,
    client_file_list_path_prefix: CLIENT_FILE_LIST_PATH_PREFIX,
    client_file_list_path_suffix: CLIENT_FILE_LIST_PATH_SUFFIX,
    default_client_number: DEFAULT_CLIENT_NUMBER,
    initial_client_list_url: INITIAL_CLIENT_LIST_URL,
    last_client_version_file: LAST_CLIENT_VERSION_FILE,
    last_client_version_section: "CMS",
    data_dir: "mxd",
    data_subdir: "Data",
    region_label: "CMS",
    product_id: "5",
    zone_tag: "zone5_8848_v3",
};

// ── Thread-local config override ────────────────────────────────────────────

use std::sync::RwLock;

static CONFIG_OVERRIDE: RwLock<Option<CmsConfig>> = RwLock::new(None);

/// Return the currently active [`CmsConfig`], falling back to [`CMS_CONFIG`].
pub(crate) fn config() -> CmsConfig {
    CONFIG_OVERRIDE
        .read()
        .unwrap()
        .clone()
        .unwrap_or(CMS_CONFIG)
}

/// Return the currently active data directory name (e.g. `"mxd"`, `"mxdclassic"`).
pub(crate) fn data_dir() -> &'static str {
    config().data_dir
}

/// Temporarily override the active config for the duration of `f`.
///
/// Uses a global [`RwLock`] so spawned worker threads also see the override.
/// Used by [`crate::cms_cw`] to switch all URL-dependent functions to
/// CW endpoints without duplicating their implementations.
pub(crate) fn with_config<T>(cfg: CmsConfig, f: impl FnOnce() -> T) -> T {
    *CONFIG_OVERRIDE.write().unwrap() = Some(cfg);
    // No guard needed - `f()` runs synchronously and any scoped threads it
    // spawns will join before `f()` returns.  Clear on return.
    let result = f();
    *CONFIG_OVERRIDE.write().unwrap() = None;
    result
}

/// Base64-encoded DER (SubjectPublicKeyInfo) of the RSA public key used to
/// decrypt the control-file `md5key` values.
const RSA_PUBLIC_KEY_DER_B64: &str = "MIGfMA0GCSqGSIb3DQEBAQUAA4GNADCBiQKBgQCbHyTRH+DWw75sjRijIHobLf2rMNE3ob36WrpZePKU8V9ePQlLXvCVCQq4uFSF2KDtJwm9IBoSHzka36c38yMfYk/+FO/uIjcWOhgyzGbDajHQqtsKSTGqCWuoDdJiBDdb/fAVyvUToTaRFwpc8hYLn62iO8zhpevAa4tWgHDPFwIDAQAB";

/// Parse the embedded RSA public key.
fn public_key() -> Result<RsaPublicKey> {
    let der = base64::engine::general_purpose::STANDARD
        .decode(RSA_PUBLIC_KEY_DER_B64)
        .context("failed to base64-decode RSA public key")?;
    RsaPublicKey::from_public_key_der(&der).context("failed to parse RSA public key")
}

/// Fetch the CMS control file and compute the launcher challenge key.
///
/// The challenge key is the concatenation of the first 16 characters of the
/// decrypted `client` md5key and the last 16 characters of the decrypted
/// `server-let` md5key.
pub fn get_challenge_key(agent: &ureq::Agent) -> Result<String> {
    let xml = fetch_ctrl_xml(agent).context("failed to fetch v3ctrl.xml")?;
    challenge_from_xml(&xml)
}

/// Build the launcher challenge key from a `v3ctrl.xml` document.
fn challenge_from_xml(xml: &str) -> Result<String> {
    let (server_let_hex, client_hex) =
        extract_md5keys(xml).context("failed to parse md5keys from v3ctrl.xml")?;

    let public_key = public_key()?;

    let server_let = decrypt_md5key(&public_key, &server_let_hex)
        .context("failed to decrypt server-let md5key")?;
    let client =
        decrypt_md5key(&public_key, &client_hex).context("failed to decrypt client md5key")?;

    build_challenge_key(&client, &server_let)
}

/// Download the control file as text.
fn fetch_ctrl_xml(agent: &ureq::Agent) -> Result<String> {
    // The document declares `encoding="gbk"`, but every value we care about is
    // ASCII hex, so a lossy UTF-8 decode is sufficient.
    http_get_text(agent, &config().ctrl_xml_url).context("HTTP request failed")
}

/// Perform a GET request and return the response body as (lossy) UTF-8 text.
///
/// Retries up to [`HTTP_GET_TEXT_RETRIES`] times on transient failures (timeouts,
/// connection errors, read errors). The last error is returned if all attempts fail.
fn http_get_text(agent: &ureq::Agent, url: &str) -> Result<String> {
    http_get_text_with(agent, url, 10)
}

/// Like [`http_get_text`] with an explicit retry count (`0` = single attempt).
fn http_get_text_with(agent: &ureq::Agent, url: &str, retries: usize) -> Result<String> {
    let mut last_err = anyhow!("no attempts made");

    for _ in 0..=retries {
        let resp = match agent.get(url).call().context("HTTP request failed") {
            Ok(r) => r,
            Err(e) => {
                last_err = e;
                continue;
            }
        };

        let mut reader = resp.into_reader();
        let mut buf = Vec::new();
        match std::io::Read::read_to_end(&mut reader, &mut buf)
            .context("failed to read response body")
        {
            Ok(_) => return Ok(String::from_utf8_lossy(&buf).into_owned()),
            Err(e) => {
                last_err = e;
                continue;
            }
        }
    }

    Err(last_err)
}

/// Extract the `server-let` and `client` md5key hex strings from the XML.
fn extract_md5keys(xml: &str) -> Result<(String, String)> {
    // roxmltree only supports UTF-8; rewrite the declared encoding so the
    // (ASCII) document parses cleanly.
    let sanitized = xml.replacen("encoding=\"gbk\"", "encoding=\"utf-8\"", 1);
    let doc = roxmltree::Document::parse(&sanitized).context("invalid XML")?;

    let server_let = find_md5key(&doc, "server-let")
        .ok_or_else(|| anyhow!("missing <server-let><md5key> element"))?;
    let client =
        find_md5key(&doc, "client").ok_or_else(|| anyhow!("missing <client><md5key> element"))?;

    Ok((server_let, client))
}

/// Find the text of `<parent><md5key>...</md5key></parent>` for the given parent tag.
fn find_md5key(doc: &roxmltree::Document, parent_tag: &str) -> Option<String> {
    doc.descendants()
        .find(|n| n.has_tag_name(parent_tag))?
        .children()
        .find(|c| c.has_tag_name("md5key"))?
        .text()
        .map(|t| t.trim().to_owned())
}

/// Apply the public RSA operation to a hex-encoded ciphertext and strip the
/// PKCS#1 v1.5 padding, returning the decrypted UTF-8 payload.
fn decrypt_md5key(public_key: &RsaPublicKey, hex_ciphertext: &str) -> Result<String> {
    let cipher_bytes = hex::decode(hex_ciphertext).context("md5key is not valid hex")?;

    // m = c^e mod n
    let c = BigUint::from_bytes_be(&cipher_bytes);
    let m = c.modpow(public_key.e(), public_key.n());

    // Left-pad to the modulus size so the PKCS#1 block structure is intact.
    let mut block = m.to_bytes_be();
    let key_size = public_key.size();
    if block.len() < key_size {
        let mut padded = vec![0u8; key_size - block.len()];
        padded.extend_from_slice(&block);
        block = padded;
    }

    let payload = pkcs1_unpad(&block)?;
    String::from_utf8(payload).context("decrypted md5key is not valid UTF-8")
}

/// Strip PKCS#1 v1.5 padding (block type 01 or 02) and return the payload.
///
/// The block layout is: `00 || BT || PS || 00 || payload`, where `BT` is the
/// block type and `PS` is the padding string.
fn pkcs1_unpad(block: &[u8]) -> Result<Vec<u8>> {
    if block.len() < 11 || block[0] != 0x00 || (block[1] != 0x01 && block[1] != 0x02) {
        bail!("invalid PKCS#1 padding");
    }

    // Find the 0x00 separator that terminates the padding string.
    let sep = block[2..]
        .iter()
        .position(|&b| b == 0x00)
        .map(|p| p + 2)
        .ok_or_else(|| anyhow!("PKCS#1 padding separator not found"))?;

    Ok(block[sep + 1..].to_vec())
}

/// Build the challenge key from the decrypted `client` and `server-let` keys.
fn build_challenge_key(client: &str, server_let: &str) -> Result<String> {
    if client.len() < 16 || server_let.len() < 16 {
        bail!("decrypted keys are too short to build a challenge key");
    }

    let client_head = &client[..16];
    let server_let_tail = &server_let[server_let.len() - 16..];

    Ok(format!("{client_head}{server_let_tail}"))
}

/// Return the current UTC+8 time as a number in `yyyyMMddHHmm` format.
///
/// For example, `2026-06-23 18:38` (UTC+8) is returned as `202606231838`.
pub fn get_current_utc8_time() -> u64 {
    // UTC+8 is a fixed offset of 8 hours east, so it is unaffected by DST.
    let offset = FixedOffset::east_opt(8 * 3600).expect("UTC+8 is a valid offset");
    let now = Utc::now().with_timezone(&offset);
    now.format("%Y%m%d%H%M")
        .to_string()
        .parse()
        .expect("yyyyMMddHHmm is always a valid number")
}

/// A single incremental patch entry parsed from the patch metadata
/// (`ver2.dat`). Only the fields relevant for listing and applying are captured.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct PatchPackage {
    /// Source version the patch upgrades from (e.g. `0.0.0.1`).
    pub from: String,
    /// Target version the patch upgrades to (e.g. `0.0.0.3`).
    pub to: String,
    /// Human-facing display version (e.g. `v222`).
    #[serde(rename = "versionView")]
    pub version_view: String,
    /// Path (relative to the patch `baseUrl`) of this patch's `FileList.dat`,
    /// e.g. `/0.0.0.14-0.0.0.15-<hash>/5_0.0.0.14-0.0.0.15_FileList.dat`.
    #[serde(rename = "fileListUrl")]
    pub file_list_url: String,
}

/// The patch metadata document (`ver2.dat`): a base URL plus the list of
/// published incremental patches.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct PatchData {
    /// Base URL the patch `fileListUrl`s are relative to, e.g.
    /// `https://mxdver0.jijiagames.com/v3client/build/5/8848/diff`.
    #[serde(rename = "baseUrl")]
    pub base_url: String,
    /// Every published patch, in chained order.
    pub packages: Vec<PatchPackage>,
    /// Minimum full-client version that is guaranteed to be available as a
    /// download (e.g. `"0.0.0.20"`).  When the latest full client does not yet
    /// contain the post-patch files, this version's files can be used as a
    /// stable baseline for repair.
    #[serde(default)]
    pub must: Option<String>,
}

/// Build an HTTP agent for small metadata/control requests.
///
/// A short ([`METADATA_TIMEOUT`]) read/connect timeout is applied so a stalled
/// connection fails fast instead of hanging; [`http_get_text`] then retries it.
/// The endpoints this is used for serve small, static files, so a slow link
/// only ever needs brief pauses.
pub(crate) fn metadata_agent(allow_insecure: bool, proxy: Option<&str>) -> ureq::Agent {
    crate::net::agent_builder(allow_insecure, proxy)
        .timeout_read(METADATA_TIMEOUT)
        .timeout_connect(METADATA_TIMEOUT)
        .build()
}

/// Fetch and parse the CMS patch metadata (`ver2.dat`).
///
/// The metadata is a JSON document served without any signing/challenge. The
/// request uses [`metadata_agent`], so a stalled connection times out after
/// [`METADATA_TIMEOUT`] and is retried by [`http_get_text`].
pub fn get_patch_data(allow_insecure: bool, proxy: Option<&str>) -> Result<PatchData> {
    let agent = metadata_agent(allow_insecure, proxy);
    let body = http_get_text(&agent, config().patch_data_url).context("failed to fetch patch metadata")?;
    serde_json::from_str(&body).context("failed to parse patch metadata JSON")
}

/// Fetch a patch's `FileList.dat` (signed) and return the sum of all zip
/// part sizes in bytes.
///
/// `base_url` and `file_list_url` come from [`PatchData`] and [`PatchPackage`]
/// respectively.  The download host is stripped from `base_url` and the
/// resulting path is signed with `challenge_code` before fetching.
pub fn get_patch_total_size(
    agent: &ureq::Agent,
    challenge_code: &str,
    base_url: &str,
    file_list_url: &str,
) -> Result<u64> {
    Ok(get_patch_file_sizes(agent, challenge_code, base_url, file_list_url)?
        .iter()
        .map(|(_, size)| *size)
        .sum())
}

/// Fetch a patch's `FileList.dat` (signed) and return each zip part as a
/// `(url, size_in_bytes)` pair.
///
/// `base_url` and `file_list_url` come from [`PatchData`] and [`PatchPackage`]
/// respectively.  The download host is stripped from `base_url` and the
/// resulting path is signed with `challenge_code` before fetching.
pub fn get_patch_file_sizes(
    agent: &ureq::Agent,
    challenge_code: &str,
    base_url: &str,
    file_list_url: &str,
) -> Result<Vec<(String, u64)>> {
    let base_path = strip_download_host(base_url);
    let path = format!("{base_path}{file_list_url}");
    let t = get_current_utc8_time();
    let url = build_signed_url(challenge_code, t, &path);
    let json =
        http_get_text(agent, &url).context("failed to fetch patch FileList.dat for sizing")?;
    let fl: crate::cms_patch::PatchFileList =
        serde_json::from_str(&json).context("failed to parse patch FileList.dat for sizing")?;
    Ok(fl
        .file_list
        .iter()
        .map(|z| (z.url.clone(), z.size.parse::<u64>().unwrap_or(0)))
        .collect())
}

/// Strip the leading download host from a full URL, returning the path portion
/// (e.g. `https://mxdver0.jijiagames.com/v3client/...` -> `/v3client/...`).
///
/// If `url` does not start with the known [`DOWNLOAD_HOST`], it is returned
/// unchanged (it may already be a host-relative path).
pub(crate) fn strip_download_host(url: &str) -> &str {
    url.strip_prefix(config().download_host).unwrap_or(url)
}

/// Summary information parsed from a client file list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildInfo {
    /// Build number (e.g. `1026`).
    pub number: u32,
    /// Client version, taken from the header line (e.g. `0.0.0.16`).
    pub version: String,
    /// Display version (e.g. `"V226.2"`) parsed from the server's
    /// `LocalVersion3.xml`, when available.
    pub version_view: Option<String>,
    /// `Last-Modified` header from the file-list response, when available.
    pub last_modified: Option<String>,
    /// Total size of all files in the build, in bytes.
    pub total_size: u64,
}

/// Summary information parsed from a client file list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientFileList {
    /// Build number discovered by exhaustive search (e.g. `1021`).
    pub build_number: u32,
    /// Client version, taken from the last field of the header line (e.g. `0.0.0.15`).
    pub version: String,
    /// Display version (e.g. `"V226.1"`) parsed from the server's
    /// `LocalVersion3.xml`, when that file is included in the build manifest.
    pub local_version_view: Option<String>,
    /// Sum of the size field across all file entries, in bytes.
    pub total_size: u64,
    /// Number of file entries (non-empty lines, excluding the header line).
    pub file_count: usize,
}

/// Resolve a build and fetch the raw `client_all_files_list.dat` contents.
///
/// When `build` is `Some(BuildSelection::Specific(n))`, the manifest for build
/// `n` is fetched directly and an error is returned if that build does not exist
/// on the server. `Some(BuildSelection::Default)` uses the build advertised by
/// the launcher's initial file list. When `build` is `None`, the latest build
/// is discovered by exhaustive search.
///
/// Returns the build number and the manifest text.
pub fn get_client_file_list_manifest(
    allow_insecure: bool,
    proxy: Option<&str>,
    build: Option<BuildSelection>,
) -> Result<(u32, String)> {
    let agent = crate::net::agent(allow_insecure, proxy);
    let challenge_code = get_challenge_key(&agent).context("failed to obtain challenge code")?;

    fetch_build_and_contents(&agent, &challenge_code, build)
}

/// Fetch the raw `client_all_files_list.dat` contents for the selected build.
///
/// See [`get_client_file_list_manifest`] for the meaning of `build`.
pub fn get_client_file_list_contents(allow_insecure: bool, proxy: Option<&str>, build: Option<BuildSelection>) -> Result<String> {
    Ok(get_client_file_list_manifest(allow_insecure, proxy, build)?.1)
}

/// Regenerate a `client_all_files_list.dat` from the files installed under
/// `client_dir`, using the active region configuration.
pub fn generate_manifest(client_dir: &Path, build: u32, out_path: &Path) -> Result<()> {
    generate_manifest_with(client_dir, build, out_path, &config())
}

/// Regenerate a client file list using an explicit `cfg`.
///
/// Every regular file under `<client_dir>/<data_dir>` is listed as
/// `<data_dir>\<relative path>|<size>|<UPPERCASE MD5>`, prefixed with the
/// header `<download host><build path><build>|<product id>|<version>`. The
/// version is read from the client's `LocalVersion3.xml`; the patcher's
/// `DataBk` directory and `.incomplete` sidecars are skipped.
pub(crate) fn generate_manifest_with(
    client_dir: &Path,
    build: u32,
    out_path: &Path,
    cfg: &CmsConfig,
) -> Result<()> {
    let data_root = client_dir.join(cfg.data_dir);
    if !data_root.is_dir() {
        bail!(
            "'{}' is not a {} client directory: '{}' was not found",
            client_dir.display(),
            cfg.region_label,
            data_root.display()
        );
    }

    let version = read_local_client_version_with(client_dir, cfg).ok_or_else(|| {
        anyhow!(
            "failed to read the client version from '{}'; the client directory \
             must contain a downloaded client",
            data_root.join("LocalVersion3.xml").display()
        )
    })?;

    let mut files = Vec::new();
    walk_manifest_files(&data_root, true, client_dir, &mut files)?;
    if files.is_empty() {
        bail!("no files found under '{}'", data_root.display());
    }

    // Do not list the manifest itself when it is written inside the client tree
    // and already exists there.
    if let Ok(out_canon) = out_path.canonicalize() {
        files.retain(|f| {
            f.path
                .canonicalize()
                .map(|p| p != out_canon)
                .unwrap_or(true)
        });
    }

    files.sort_by(|a, b| {
        a.rel
            .to_ascii_lowercase()
            .cmp(&b.rel.to_ascii_lowercase())
            .then_with(|| a.rel.cmp(&b.rel))
    });

    let header = format!(
        "{}{}{build}|{}|{version}",
        cfg.download_host, cfg.client_file_list_path_prefix, cfg.product_id
    );

    let total_bytes: u64 = files.iter().map(|f| f.size).sum();
    let pb = ProgressBar::new(total_bytes);
    pb.set_style(
        ProgressStyle::with_template(
            "  [{elapsed_precise}] [{bar:32.cyan/blue}] {bytes}/{total_bytes} ({binary_bytes_per_sec})",
        )
        .unwrap()
        .progress_chars("=>-"),
    );
    pb.enable_steady_tick(Duration::from_millis(120));

    let mut contents = String::with_capacity(64 + files.len() * 96);
    contents.push_str(&header);
    contents.push('\n');
    for file in &files {
        let md5 = md5_file_with(&file.path, |n| pb.inc(n))
            .with_context(|| format!("failed to hash {}", file.rel))?;
        contents.push_str(&file.rel);
        contents.push('|');
        contents.push_str(&file.size.to_string());
        contents.push('|');
        contents.push_str(&md5.to_ascii_uppercase());
        contents.push('\n');
    }
    pb.finish_and_clear();

    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("failed to create directory {}", parent.display()))?;
        }
    }
    std::fs::write(out_path, contents.as_bytes())
        .with_context(|| format!("failed to write manifest to {}", out_path.display()))?;

    println!(
        "wrote {} file entries to {}",
        files.len(),
        out_path.display()
    );
    Ok(())
}

/// A file discovered while regenerating a client file list.
struct ManifestSource {
    /// Absolute or client-relative path used to read the file.
    path: PathBuf,
    /// Manifest path with backslashes, relative to `client_dir`
    /// (e.g. `mxd\Data\Base\Base.wz`).
    rel: String,
    size: u64,
}

/// Recursively collect the files under `dir`, skipping the patcher's `DataBk`
/// backup (directly under the data directory) and `.incomplete` sidecars.
fn walk_manifest_files(
    dir: &Path,
    is_data_root: bool,
    client_dir: &Path,
    out: &mut Vec<ManifestSource>,
) -> Result<()> {
    let mut entries: Vec<std::fs::DirEntry> = std::fs::read_dir(dir)
        .with_context(|| format!("failed to read directory {}", dir.display()))?
        .collect::<std::io::Result<Vec<_>>>()
        .with_context(|| format!("failed to read directory {}", dir.display()))?;
    entries.sort_by_key(|e| e.file_name());

    for entry in entries {
        let file_type = entry
            .file_type()
            .with_context(|| format!("failed to inspect {}", entry.path().display()))?;
        let name = entry.file_name();
        let name = name.to_string_lossy();

        if file_type.is_dir() {
            if is_data_root && name.eq_ignore_ascii_case("DataBk") {
                continue;
            }
            walk_manifest_files(&entry.path(), false, client_dir, out)?;
        } else if file_type.is_file() {
            if name.starts_with(".incomplete") {
                continue;
            }
            let path = entry.path();
            let size = entry
                .metadata()
                .with_context(|| format!("failed to read metadata of {}", path.display()))?
                .len();
            let rel = path
                .strip_prefix(client_dir)
                .with_context(|| format!("failed to resolve path of {}", path.display()))?
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("\\");
            out.push(ManifestSource { path, rel, size });
        }
    }

    Ok(())
}

/// Read the client version (`version.v`) from
/// `<client_dir>/<data_dir>/LocalVersion3.xml` using the given configuration.
pub(crate) fn read_local_client_version_with(
    client_dir: &Path,
    cfg: &CmsConfig,
) -> Option<String> {
    let path = client_dir
        .join(cfg.data_dir)
        .join("LocalVersion3.xml");
    let contents = std::fs::read_to_string(path).ok()?;
    parse_version_from_local_xml(&contents, cfg.zone_tag)
}

/// Read the client version (`version.v`) from the active region's
/// `<client_dir>/<data_dir>/LocalVersion3.xml`.
pub(crate) fn read_local_client_version(client_dir: &Path) -> Option<String> {
    read_local_client_version_with(client_dir, &config())
}

/// Extract `<zone>{"version":{"v":"..."}}</zone>` from a `LocalVersion3.xml`.
fn parse_version_from_local_xml(contents: &str, zone: &str) -> Option<String> {
    let tag = format!("<{zone}>");
    let start = contents.find(&tag)? + tag.len();
    let end = contents[start..].find(&format!("</{zone}>"))? + start;
    let json: serde_json::Value = serde_json::from_str(&contents[start..end]).ok()?;
    let version = json.get("version")?.get("v")?.as_str()?.to_owned();
    if version.is_empty() {
        None
    } else {
        Some(version)
    }
}

/// Download and parse the client file list, returning both the summary and the
/// full list of `(forward-slash path, size)` pairs for every file entry.
///
/// See [`get_client_file_list_contents`] for the meaning of `build`.
pub fn get_client_file_list_full(allow_insecure: bool, proxy: Option<&str>, build: Option<BuildSelection>) -> Result<(ClientFileList, Vec<(String, u64)>)> {
    let agent = crate::net::agent(allow_insecure, proxy);
    let challenge_code = get_challenge_key(&agent).context("failed to obtain challenge code")?;

    let (number, contents) = fetch_build_and_contents(&agent, &challenge_code, build)?;

    let (mut info, entries) = parse_client_file_list_with_paths(&contents)?;
    info.build_number = number;

    // If LocalVersion3.xml is part of this build's manifest, try fetching and
    // parsing it to obtain the display version view (e.g. "V226.1").
    info.local_version_view = if entries
        .iter()
        .any(|(p, _)| p.eq_ignore_ascii_case(&format!("{}/LocalVersion3.xml", config().data_dir)))
    {
        fetch_local_version_xml_view(&agent, &challenge_code, &info.version, &contents)
    } else {
        None
    };

    Ok((info, entries))
}

/// Parse just the total size of all files from client-file-list contents,
/// without allocating the full entry list.
fn parse_total_size_from_file_list(contents: &str) -> u64 {
    let mut total: u64 = 0;
    for line in contents.lines().skip(1) {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(size_str) = line.split('|').nth(1) {
            if let Ok(size) = size_str.trim().parse::<u64>() {
                total += size;
            }
        }
    }
    total
}

/// List all builds from `since` up to the latest, returning each build's
/// number, version string, total file size, and (when available) display
/// version view.
///
/// Builds are probed in parallel and results are returned in increasing order.
pub fn list_builds_since(
    allow_insecure: bool,
    proxy: Option<&str>,
    since: u32,
) -> Result<Vec<BuildInfo>> {
    let agent = crate::net::agent(allow_insecure, proxy);
    let challenge = get_challenge_key(&agent).context("failed to obtain challenge code")?;

    let latest = discover_latest_client_number_with(&agent, &challenge)?;
    if since > latest {
        return Ok(Vec::new());
    }

    let count = latest - since + 1;
    let results: Mutex<Vec<BuildInfo>> = Mutex::new(Vec::with_capacity(count as usize));
    let cursor = AtomicU32::new(since);

    std::thread::scope(|scope| {
        for _ in 0..PARALLEL_PROBES {
            scope.spawn(|| loop {
                let num = cursor.fetch_add(1, Ordering::Relaxed);
                if num > latest {
                    break;
                }
                if let Ok(Some((contents, last_modified))) = fetch_client_file_list_for(&agent, &challenge, num) {
                    let version = contents
                        .lines()
                        .find(|l| !l.trim().is_empty())
                        .and_then(|h| h.rsplit('|').next().map(|s| s.trim().to_owned()))
                        .unwrap_or_default();
                    let total_size = parse_total_size_from_file_list(&contents);
                    let version_view = fetch_local_version_xml_view(
                        &agent, &challenge, &version, &contents,
                    );
                    results.lock().unwrap().push(BuildInfo {
                        number: num,
                        version,
                        version_view,
                        last_modified,
                        total_size,
                    });
                }
            });
        }
    });

    let mut list = results.into_inner().unwrap();
    list.sort_by_key(|b| b.number);
    Ok(list)
}

/// Download and save the client file list for every available build in
/// `since..=latest`, writing each to
/// `<dest_dir>/<build>/client_all_files_list.dat`.
///
/// Builds that do not exist on the server are skipped. Returns the saved build
/// numbers in ascending order.
pub fn save_manifests_since(
    since: u32,
    dest_dir: &Path,
    allow_insecure: bool,
    proxy: Option<&str>,
) -> Result<Vec<u32>> {
    let agent = crate::net::agent(allow_insecure, proxy);
    let challenge = get_challenge_key(&agent).context("failed to obtain challenge code")?;

    let latest = discover_latest_client_number_with(&agent, &challenge)?;
    if since > latest {
        return Ok(Vec::new());
    }

    println!("fetching manifests for builds {since} to {latest}...");

    let count = latest - since + 1;
    let results: Mutex<Vec<(u32, String)>> = Mutex::new(Vec::with_capacity(count as usize));
    let cursor = AtomicU32::new(since);

    std::thread::scope(|scope| {
        for _ in 0..PARALLEL_PROBES {
            scope.spawn(|| loop {
                let number = cursor.fetch_add(1, Ordering::Relaxed);
                if number > latest {
                    break;
                }
                if let Ok(Some((contents, _))) = fetch_client_file_list_for(&agent, &challenge, number)
                {
                    results.lock().unwrap().push((number, contents));
                }
            });
        }
    });

    let mut manifests = results.into_inner().unwrap();
    manifests.sort_by_key(|(number, _)| *number);
    write_manifests(dest_dir, &manifests)?;

    Ok(manifests.into_iter().map(|(number, _)| number).collect())
}

/// Write each manifest to `<dest_dir>/<build>/client_all_files_list.dat`,
/// overwriting any existing file.
fn write_manifests(dest_dir: &Path, manifests: &[(u32, String)]) -> Result<()> {
    for (number, contents) in manifests {
        let dir = dest_dir.join(number.to_string());
        std::fs::create_dir_all(&dir)
            .with_context(|| format!("failed to create directory {}", dir.display()))?;
        let path = dir.join(CLIENT_FILE_LIST_FILE_NAME);
        std::fs::write(&path, contents.as_bytes())
            .with_context(|| format!("failed to write manifest to {}", path.display()))?;
    }
    Ok(())
}

/// Resolve a build number and fetch the corresponding file-list contents.
///
/// `Some(BuildSelection::Specific(n))` fetches the manifest for `n` directly and
/// errors when the build does not exist on the server.
/// `Some(BuildSelection::Default)` downloads the launcher's public initial file
/// list and uses the build number recorded in its header.
/// `None` discovers the latest build by exhaustive search (see
/// [`discover_latest_client_number_with`]) and fetches its manifest.
fn fetch_build_and_contents(
    agent: &ureq::Agent,
    challenge: &str,
    build: Option<BuildSelection>,
) -> Result<(u32, String)> {
    match build {
        Some(BuildSelection::Specific(number)) => {
            match fetch_client_file_list_for(agent, challenge, number)? {
                Some((contents, _)) => Ok((number, contents)),
                None => bail!("build {number} does not exist or is not available on the server"),
            }
        }
        Some(BuildSelection::Default) => {
            let url = config().initial_client_list_url;
            let contents = http_get_text(agent, url)
                .context("failed to download the default client file list")?;
            let number = parse_client_number_from_header(&contents)
                .context("failed to read the build number from the default client file list")?;
            Ok((number, contents))
        }
        None => {
            let number = discover_latest_client_number_with(agent, challenge)?;
            let utc8_time = get_current_utc8_time();
            let url = build_signed_url(challenge, utc8_time, &client_file_list_path(number));
            let contents =
                http_get_text(agent, &url).context("failed to download client file list")?;
            Ok((number, contents))
        }
    }
}

/// Parse a client file list, returning both the summary and a
/// `(forward-slash path, size)` pair for every file entry.
pub(crate) fn parse_client_file_list_with_paths(contents: &str) -> Result<(ClientFileList, Vec<(String, u64)>)> {
    let mut lines = contents.lines().filter(|l| !l.trim().is_empty());

    let header = lines.next().context("client file list is empty")?;
    let version = header
        .rsplit('|')
        .next()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| anyhow!("missing version in client file list header"))?
        .trim()
        .to_owned();

    let mut total_size: u64 = 0;
    let mut entries: Vec<(String, u64)> = Vec::new();
    for line in lines {
        let mut parts = line.split('|');
        let raw_path = parts
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow!("missing path field in entry: {line}"))?;
        let size_str = parts
            .next()
            .map(str::trim)
            .ok_or_else(|| anyhow!("missing size field in entry: {line}"))?;
        let size = size_str
            .parse::<u64>()
            .with_context(|| format!("invalid size field in entry: {line}"))?;
        total_size += size;
        entries.push((raw_path.replace('\\', "/"), size));
    }

    let file_count = entries.len();
    Ok((
        ClientFileList {
            build_number: 0,
            version,
            local_version_view: None,
            total_size,
            file_count,
        },
        entries,
    ))
}

/// Parse a client file list and resolve its display version view.
///
/// The view (e.g. `V230.1`) is read from the build's `LocalVersion3.xml` on the
/// download CDN, falling back to the patch metadata. The lookup is best-effort
/// and uses short, single-attempt requests so it never stalls a check when the
/// origin endpoints are unreachable; when it fails the view stays `None`.
pub(crate) fn parse_client_file_list_with_view(
    allow_insecure: bool,
    proxy: Option<&str>,
    contents: &str,
) -> Result<(ClientFileList, Vec<(String, u64)>)> {
    let (mut info, entries) = parse_client_file_list_with_paths(contents)?;
    info.local_version_view = resolve_version_view(allow_insecure, proxy, contents);
    Ok((info, entries))
}

/// Resolve the display version views for several raw client file lists,
/// sharing a single control-file (challenge key) request.
pub(crate) fn resolve_version_views(
    allow_insecure: bool,
    proxy: Option<&str>,
    manifests: &[String],
) -> Vec<Option<String>> {
    let agent = view_lookup_agent(allow_insecure, proxy);
    let challenge = view_lookup_challenge(&agent);

    manifests
        .iter()
        .map(|contents| {
            challenge
                .as_deref()
                .and_then(|challenge| resolve_version_view_with(&agent, challenge, contents))
        })
        .collect()
}

/// Resolve the display version view for raw client file list `contents`.
fn resolve_version_view(
    allow_insecure: bool,
    proxy: Option<&str>,
    contents: &str,
) -> Option<String> {
    let agent = view_lookup_agent(allow_insecure, proxy);
    let challenge = view_lookup_challenge(&agent)?;
    resolve_version_view_with(&agent, &challenge, contents)
}

/// Build a short-timeout agent for optional display-version lookups.
fn view_lookup_agent(allow_insecure: bool, proxy: Option<&str>) -> ureq::Agent {
    crate::net::agent_builder(allow_insecure, proxy)
        .timeout_connect(VIEW_LOOKUP_TIMEOUT)
        .timeout_read(VIEW_LOOKUP_TIMEOUT)
        .build()
}

/// Fetch the launcher challenge key with a single attempt.
fn view_lookup_challenge(agent: &ureq::Agent) -> Option<String> {
    let xml = http_get_text_with(agent, config().ctrl_xml_url, 0).ok()?;
    challenge_from_xml(&xml).ok()
}

/// Resolve the display version view using an existing agent and challenge key.
fn resolve_version_view_with(
    agent: &ureq::Agent,
    challenge: &str,
    contents: &str,
) -> Option<String> {
    let (_, entries) = parse_client_file_list_with_paths(contents).ok()?;

    let version = contents
        .lines()
        .find(|line| !line.trim().is_empty())
        .and_then(|header| header.rsplit('|').next())
        .unwrap_or("")
        .trim()
        .to_owned();

    let local_version_path = format!("{}/LocalVersion3.xml", config().data_dir);
    let has_local_version = entries
        .iter()
        .any(|(path, _)| path.eq_ignore_ascii_case(&local_version_path));

    if has_local_version {
        fetch_local_version_xml_view_with(agent, challenge, &version, contents, 0)
    } else {
        fetch_version_view_for_with(agent, &version, 0)
    }
}

/// Build a signed download URL for an arbitrary `path` (relative to the host).
///
/// The path is signed with an MD5 of `<challengeCode><utc8Time><path>`, and the
/// resulting URL is `<host>/<utc8Time>/<md5><path>`.
pub(crate) fn build_signed_url(challenge_code: &str, utc8_time: u64, path: &str) -> String {
    build_signed_url_for_host(config().download_host, challenge_code, utc8_time, path)
}

/// Try fetching `LocalVersion3.xml` for the current build and parse its
/// `view` field (e.g. `"V226.1"`).  Returns `None` when the download fails
/// or the XML is malformed.
fn fetch_local_version_xml_view(
    agent: &ureq::Agent,
    challenge_code: &str,
    version: &str,
    contents: &str,
) -> Option<String> {
    fetch_local_version_xml_view_with(agent, challenge_code, version, contents, 10)
}

/// Like [`fetch_local_version_xml_view`] with an explicit retry count.
fn fetch_local_version_xml_view_with(
    agent: &ureq::Agent,
    challenge_code: &str,
    version: &str,
    contents: &str,
    retries: usize,
) -> Option<String> {
    // Re-parse the header to obtain the domain and base path.
    let header = contents.lines().find(|l| !l.trim().is_empty())?;
    let (domain, base_path) = parse_header_location(header).ok()?;

    let dd = config().data_dir;
    let raw_path = format!("{dd}\\LocalVersion3.xml");
    let obf_name = obfuscated_file_name(version, &raw_path);
    let path = format!("{base_path}/{dd}/{obf_name}");
    let utc8_time = get_current_utc8_time();
    let url = build_signed_url_for_host(&domain, challenge_code, utc8_time, &path);

    let body = http_get_text_with(agent, &url, retries).ok()?;
    parse_local_version_xml_view(&body)
}

/// Extract the `view` field from a `LocalVersion3.xml` body.
fn parse_local_version_xml_view(xml: &str) -> Option<String> {
    let zone = config().zone_tag;
    let tag = format!("<{zone}>");
    let start = xml.find(&tag)? + tag.len();
    let end = xml.find(&format!("</{zone}>"))?;
    let json: serde_json::Value = serde_json::from_str(&xml[start..end]).ok()?;
    let view = json.get("version")?.get("view")?.as_str()?.to_owned();
    if view.is_empty() { None } else { Some(view) }
}

/// Like [`build_signed_url`] but uses a custom `host`
/// (e.g. `https://mxdcclient.jijiagames.com`).
pub(crate) fn build_signed_url_for_host(
    host: &str,
    challenge_code: &str,
    utc8_time: u64,
    path: &str,
) -> String {
    let signature_input = format!("{challenge_code}{utc8_time}{path}");
    let signature = md5_hex(&signature_input);
    format!("{host}/{utc8_time}/{signature}{path}")
}

/// Fetch the client file list for a specific build `number`.
///
/// Returns `Ok(Some(contents))` when the list exists (HTTP 200), `Ok(None)` when
/// the server reports it as unavailable (HTTP 403 or 404), and `Ok(None)` when
/// all retries are exhausted due to transient transport failures (treated as an
/// invalid/unavailable version). Up to [`FETCH_FILE_LIST_RETRIES`] retries are
/// attempted; the URL is re-signed on each attempt since it embeds a timestamp.
fn fetch_client_file_list_for(
    agent: &ureq::Agent,
    challenge_code: &str,
    number: u32,
) -> Result<Option<(String, Option<String>)>> {
    const FETCH_FILE_LIST_RETRIES: usize = 10;

    for attempt in 0..=FETCH_FILE_LIST_RETRIES {
        let utc8_time = get_current_utc8_time();
        let url = build_signed_url(challenge_code, utc8_time, &client_file_list_path(number));

        let resp = match agent.get(&url).call() {
            Ok(r) => r,
            Err(ureq::Error::Status(403, _)) | Err(ureq::Error::Status(404, _)) => {
                return Ok(None);
            }
            Err(_) if attempt < FETCH_FILE_LIST_RETRIES => continue,
            Err(_) => return Ok(None),
        };

        let last_modified = resp.header("Last-Modified").map(|s| s.to_owned());
        let mut reader = resp.into_reader();
        let mut buf = Vec::new();
        match reader.read_to_end(&mut buf) {
            Ok(_) => {
                let body = String::from_utf8_lossy(&buf).into_owned();
                return Ok(Some((body, last_modified)));
            }
            Err(_) if attempt < FETCH_FILE_LIST_RETRIES => continue,
            Err(_) => return Ok(None),
        }
    }

    Ok(None)
}

/// Discover the highest available build number by exhaustive search, reusing an
/// already-computed challenge code.
///
/// Starting from the persisted (or seeded) number, it probes the next
/// [`SEARCH_WINDOW`] numbers and takes the highest one that still returns a
/// list. The result is written back to [`LAST_CLIENT_VERSION_FILE`] for the
/// next run.
fn discover_latest_client_number_with(agent: &ureq::Agent, challenge: &str) -> Result<u32> {
    // Prefer the persisted value; otherwise seed from the launcher's published
    // number; fall back to the hardcoded default only if both are unavailable.
    let default_num = config().default_client_number;
    let start = load_last_client_version()
        .or_else(|| fetch_initial_client_number(agent))
        .unwrap_or(default_num);

    // Confirm the starting point is valid. If a stale starting value is no
    // longer available, fall back to the known-good default and search again.
    let mut current = if fetch_client_file_list_for(agent, challenge, start)?.is_some() {
        start
    } else if start != default_num
        && fetch_client_file_list_for(agent, challenge, default_num)?.is_some()
    {
        default_num
    } else {
        bail!("no client file list found to start the exhaustive search from");
    };

    // Probe the next SEARCH_WINDOW numbers across PARALLEL_PROBES threads and
    // keep the highest that still returns a list, so gaps (missing intermediate
    // builds) don't end the search prematurely.
    let base = current;
    let max_found = AtomicU32::new(current);
    let next_offset = AtomicU32::new(1);
    let first_err: Mutex<Option<anyhow::Error>> = Mutex::new(None);

    std::thread::scope(|scope| {
        let max_found = &max_found;
        let next_offset = &next_offset;
        let first_err = &first_err;
        let agent = &agent;

        for _ in 0..PARALLEL_PROBES {
            scope.spawn(move || loop {
                let offset = next_offset.fetch_add(1, Ordering::Relaxed);
                if offset > SEARCH_WINDOW {
                    break;
                }
                let candidate = base + offset;
                match fetch_client_file_list_for(agent, challenge, candidate) {
                    Ok(Some(_)) => {
                        max_found.fetch_max(candidate, Ordering::Relaxed);
                    }
                    Ok(None) => {}
                    Err(e) => {
                        let mut slot = first_err.lock().unwrap();
                        if slot.is_none() {
                            *slot = Some(e);
                        }
                        // Stop the remaining probes once any request hard-fails.
                        next_offset.store(SEARCH_WINDOW + 1, Ordering::Relaxed);
                        break;
                    }
                }
            });
        }
    });

    if let Some(e) = first_err.into_inner().unwrap() {
        return Err(e);
    }
    current = max_found.load(Ordering::Relaxed);

    save_last_client_version(current)?;
    Ok(current)
}

/// Extract the version string from a client file list header.
///
/// The header has the form `URL|5|0.0.0.20`; this returns the last
/// pipe-delimited field (e.g. `"0.0.0.20"`).
fn extract_version_from_header(contents: &str) -> Option<String> {
    let header = contents.lines().find(|l| !l.trim().is_empty())?;
    let version = header.rsplit('|').next()?.trim();
    if version.is_empty() {
        None
    } else {
        Some(version.to_owned())
    }
}

/// Find a full-client build number whose file-list header version equals
/// `target_version`.
///
/// Searches backwards from the latest known build (up to
/// [`FIND_BUILD_SEARCH_WINDOW`] candidates).  Probes run in parallel across
/// [`PARALLEL_PROBES`] threads.
fn find_build_for_version(
    agent: &ureq::Agent,
    challenge: &str,
    target_version: &str,
) -> Result<Option<u32>> {
    let latest = discover_latest_client_number_with(agent, challenge)?;
    find_build_for_version_from(agent, challenge, target_version, latest)
}

/// Like [`find_build_for_version`] but reuses an already-discovered `latest`
/// build number instead of running the exhaustive search again.
fn find_build_for_version_from(
    agent: &ureq::Agent,
    challenge: &str,
    target_version: &str,
    latest: u32,
) -> Result<Option<u32>> {
    const FIND_BUILD_SEARCH_WINDOW: u32 = 320;

    // Check the latest first - it's the most likely match.
    if let Some((contents, _)) = fetch_client_file_list_for(agent, challenge, latest)? {
        if extract_version_from_header(&contents).as_deref() == Some(target_version) {
            return Ok(Some(latest));
        }
    }

    // Search backwards in parallel.
    let start = latest.saturating_sub(1);
    let end = latest.saturating_sub(FIND_BUILD_SEARCH_WINDOW);
    if start < end {
        return Ok(None);
    }

    let found: Mutex<Option<u32>> = Mutex::new(None);
    let next_offset = AtomicU32::new(0);
    let first_err: Mutex<Option<anyhow::Error>> = Mutex::new(None);
    let total = start - end + 1;

    std::thread::scope(|scope| {
        let found = &found;
        let next_offset = &next_offset;
        let first_err = &first_err;
        let agent = &agent;

        for _ in 0..PARALLEL_PROBES {
            scope.spawn(move || loop {
                // Stop early once a match is found.
                if found.lock().unwrap().is_some() {
                    break;
                }
                let offset = next_offset.fetch_add(1, Ordering::Relaxed);
                if offset > total {
                    break;
                }
                let candidate = start.saturating_sub(offset);
                if candidate < end {
                    break;
                }
                match fetch_client_file_list_for(agent, challenge, candidate) {
                    Ok(Some((contents, _))) => {
                        if extract_version_from_header(&contents).as_deref() == Some(target_version) {
                            let mut slot = found.lock().unwrap();
                            if slot.is_none() {
                                *slot = Some(candidate);
                            }
                            // Signal other threads to stop.
                            next_offset.store(total + 1, Ordering::Relaxed);
                        }
                    }
                    Ok(None) => {}
                    Err(e) => {
                        let mut slot = first_err.lock().unwrap();
                        if slot.is_none() {
                            *slot = Some(e);
                        }
                        next_offset.store(total + 1, Ordering::Relaxed);
                    }
                }
            });
        }
    });

    if let Some(e) = first_err.into_inner().unwrap() {
        return Err(e);
    }
    Ok(found.into_inner().unwrap())
}

/// The launcher's default (initial) client list, when it publishes `version`.
///
/// The live build list can be missing the build whose manifest carries
/// `version` (for example a build hidden from the origin server), while the
/// launcher still points at a published default build. That list is unsigned,
/// always served, and already contains the full entry list, so it can be used
/// directly - no signed manifest request is needed.
fn default_client_list_for_version(
    agent: &ureq::Agent,
    version: &str,
) -> Option<(u32, String)> {
    let contents = match http_get_text(agent, config().initial_client_list_url) {
        Ok(contents) => contents,
        Err(e) => {
            crate::diagln!("warning: cannot read the default client file list: {e:#}");
            return None;
        }
    };
    let number = default_build_from_client_list(&contents, version)?;
    Some((number, contents))
}

/// Return the build number recorded in `contents` (a client file list) when its
/// header version equals `target_version`.
fn default_build_from_client_list(contents: &str, target_version: &str) -> Option<u32> {
    if extract_version_from_header(contents).as_deref() != Some(target_version) {
        return None;
    }
    parse_client_number_from_header(contents)
}

/// Size summary of a published full client, used by the upgrade-path check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClientSize {
    /// Build number the size was taken from.
    pub(crate) build: u32,
    /// Client version recorded in the build's file-list header.
    pub(crate) version: String,
    /// Sum of all file sizes in the build, in bytes.
    pub(crate) total_size: u64,
    /// `true` when `version` matched the requested target version exactly;
    /// `false` when the latest available full client was used as a fallback.
    pub(crate) exact: bool,
}

/// Locate the full client whose file-list header version equals `version` and
/// return its size.
///
/// When no exact match is published yet (e.g. patches for a version are
/// released before that version's full client), the most recent available full
/// client is returned with `exact == false` instead.
pub(crate) fn client_size_for_version(
    agent: &ureq::Agent,
    challenge: &str,
    version: &str,
) -> Result<Option<ClientSize>> {
    let latest = discover_latest_client_number_with(agent, challenge)?;

    if let Some(number) = find_build_for_version_from(agent, challenge, version, latest)? {
        if let Some((contents, _)) = fetch_client_file_list_for(agent, challenge, number)? {
            return Ok(Some(ClientSize {
                build: number,
                version: extract_version_from_header(&contents).unwrap_or_default(),
                total_size: parse_total_size_from_file_list(&contents),
                exact: true,
            }));
        }
    }

    // Fallback: the most recent available full client.
    match fetch_client_file_list_for(agent, challenge, latest)? {
        Some((contents, _)) => Ok(Some(ClientSize {
            build: latest,
            version: extract_version_from_header(&contents).unwrap_or_default(),
            total_size: parse_total_size_from_file_list(&contents),
            exact: false,
        })),
        None => Ok(None),
    }
}

/// Read the highest build number recorded in [`LAST_CLIENT_VERSION_FILE`].
///
/// Returns `None` when the file is absent or contains no parseable value.
fn load_last_client_version() -> Option<u32> {
    let cfg = config();
    let contents = std::fs::read_to_string(cfg.last_client_version_file).ok()?;
    parse_last_client_version(&contents, cfg.last_client_version_section)
}

/// Read the initial build number from the public launcher file list.
///
/// The list's header location ends in the build number (e.g. `.../apppc/961`),
/// which is returned. Any failure yields `None` so callers can fall back to
/// [`DEFAULT_CLIENT_NUMBER`].
fn fetch_initial_client_number(agent: &ureq::Agent) -> Option<u32> {
    let contents = http_get_text(agent, config().initial_client_list_url).ok()?;
    parse_client_number_from_header(&contents)
}

/// Extract the build number from the first (header) line of a file list.
///
/// The header's first field is a URL whose last path segment is the build
/// number, e.g. `https://.../apppc/961|5|0.0.0.9` -> `961`. Newer lists append
/// a 32-character hex token after the build, e.g.
/// `https://.../apppc/1308/4363a694abeed0e406550ccd9eed3d85|791001093|0.0.0.55`,
/// which is skipped.
fn parse_client_number_from_header(contents: &str) -> Option<u32> {
    let header = contents.lines().find(|l| !l.trim().is_empty())?;
    let (_, base_path) = parse_header_location(header).ok()?;
    let mut segments = base_path.rsplit('/').map(str::trim);
    let last = segments.next()?;
    let is_token = last.len() == 32 && last.bytes().all(|b| b.is_ascii_hexdigit());
    if is_token {
        segments.next()?.parse().ok()
    } else {
        last.parse().ok()
    }
}

/// Parse the `last_client_version` value out of the INI contents.
fn parse_last_client_version(contents: &str, section: &str) -> Option<u32> {
    let mut in_section = false;
    for line in contents.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            in_section = line[1..line.len()-1].trim().eq_ignore_ascii_case(section);
            continue;
        }
        if !in_section {
            continue;
        }
        if line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            if key.trim().eq_ignore_ascii_case("last_client_version") {
                if let Ok(n) = value.trim().parse::<u32>() {
                    return Some(n);
                }
            }
        }
    }
    None
}

/// Persist the highest build number to [`LAST_CLIENT_VERSION_FILE`] as INI.
fn save_last_client_version(number: u32) -> Result<()> {
    let cfg = config();
    let file = cfg.last_client_version_file;
    let section = cfg.last_client_version_section;
    // Read existing file, replace or append the section, then write back.
    let mut contents = std::fs::read_to_string(file).unwrap_or_default();
    let new_entry = format!("last_client_version = {number}\n");

    // Try to replace within the existing section.
    let section_header = format!("[{section}]");
    if let Some(sect_start) = contents.find(&section_header) {
        let sect_body_start = sect_start + section_header.len();
        // Find the next section header or end of file.
        let sect_end = contents[sect_body_start..]
            .find("\n[")
            .map(|p| sect_body_start + p + 1)
            .unwrap_or(contents.len());
        let old_body = &contents[sect_body_start..sect_end];
        let new_body = if let Some(line_start) = old_body.find("last_client_version") {
            // Replace the existing line.
            let line_end = old_body[line_start..].find('\n').map(|p| line_start + p + 1).unwrap_or(old_body.len());
            let mut s = old_body.to_string();
            s.replace_range(line_start..line_end, &new_entry);
            s
        } else {
            // Append to the section.
            format!("{old_body}{new_entry}")
        };
        contents.replace_range(sect_body_start..sect_end, &new_body);
    } else {
        // Append a new section at the end.
        if !contents.is_empty() && !contents.ends_with('\n') {
            contents.push('\n');
        }
        contents.push_str(&format!("\n{section_header}\n{new_entry}"));
    }

    std::fs::write(file, &contents)
        .with_context(|| format!("failed to write {file}"))
}

/// Compute the lowercase hex MD5 digest of `input`.
fn md5_hex(input: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())
}

/// A single file entry parsed from the client file list.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FileEntry {
    /// Path field exactly as published, using backslashes (e.g. `mxd\Data\...\Android_000.wz`).
    /// Used as-is when computing the obfuscated server-side name.
    raw_path: String,
    /// Directory portion with forward slashes and a trailing slash (e.g. `mxd/Data/Character/Android/`).
    file_location: String,
    /// File name without its directory (e.g. `Android_000.wz`).
    file_name: String,
    /// Expected size in bytes.
    file_size: u64,
    /// Expected MD5 checksum (hex, as published).
    md5_checksum: String,
}

/// Parse a single `path|size|md5` entry line into a [`FileEntry`].
fn parse_entry(line: &str) -> Result<FileEntry> {
    let mut parts = line.split('|');
    let raw_path = parts
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("missing path in entry: {line}"))?;
    let size = parts
        .next()
        .map(str::trim)
        .ok_or_else(|| anyhow!("missing size in entry: {line}"))?;
    let md5 = parts
        .next()
        .map(str::trim)
        .ok_or_else(|| anyhow!("missing md5 in entry: {line}"))?;

    let forward = raw_path.replace('\\', "/");
    let (file_location, file_name) = match forward.rfind('/') {
        Some(i) => (forward[..=i].to_owned(), forward[i + 1..].to_owned()),
        None => (String::new(), forward.clone()),
    };

    Ok(FileEntry {
        raw_path: raw_path.to_owned(),
        file_location,
        file_name,
        file_size: size
            .parse()
            .with_context(|| format!("invalid size in entry: {line}"))?,
        md5_checksum: md5.to_owned(),
    })
}

/// Split the file-list header's first field into `(domain, base_path)`.
///
/// `https://host/v3client/.../1020` -> (`https://host`, `/v3client/.../1020`).
fn parse_header_location(header: &str) -> Result<(String, String)> {
    let url = header.split('|').next().unwrap_or("").trim();
    let scheme_end = url
        .find("://")
        .map(|i| i + 3)
        .ok_or_else(|| anyhow!("header URL missing scheme: {url}"))?;
    let path_start = url[scheme_end..]
        .find('/')
        .map(|i| scheme_end + i)
        .ok_or_else(|| anyhow!("header URL missing path: {url}"))?;

    Ok((url[..path_start].to_owned(), url[path_start..].to_owned()))
}

/// Compute the obfuscated, server-side file name for an entry.
///
/// It is the uppercase MD5 of `<product_id>_<version>_<raw_path>` encoded as UTF-16LE.
fn obfuscated_file_name(version: &str, raw_path: &str) -> String {
    md5_utf16le_upper(&format!("{}_{version}_{raw_path}", config().product_id))
}

/// Compute the uppercase hex MD5 of `input` encoded as UTF-16LE (no BOM).
fn md5_utf16le_upper(input: &str) -> String {
    let mut hasher = Md5::new();
    for unit in input.encode_utf16() {
        hasher.update(unit.to_le_bytes());
    }
    hex::encode_upper(hasher.finalize())
}

/// Compute the lowercase hex MD5 of a file's contents, streaming from disk.
fn md5_file(path: &Path) -> Result<String> {
    md5_file_with(path, |_| {})
}

/// Compute the lowercase hex MD5 of a file's contents, invoking `on_read` with
/// the number of bytes read after each block.
fn md5_file_with(path: &Path, mut on_read: impl FnMut(u64)) -> Result<String> {
    use std::io::Read;

    let mut file =
        std::fs::File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let mut hasher = Md5::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        on_read(n as u64);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Return `true` if `path` already exists with the expected size and checksum.
fn is_up_to_date(path: &Path, entry: &FileEntry) -> Result<bool> {
    if !path.exists() {
        return Ok(false);
    }
    let metadata = std::fs::metadata(path)?;
    if metadata.len() != entry.file_size {
        return Ok(false);
    }
    let actual = md5_file(path)?;
    Ok(actual.eq_ignore_ascii_case(&entry.md5_checksum))
}

/// Download (or update) all client files for the CMS region into `target_dir`.
///
/// Files are downloaded with up to [`PARALLEL_FILES`] running concurrently, and
/// each large file is fetched in up to [`SEGMENTS_PER_FILE`] parallel byte-range
/// segments. Files already present with the expected size and checksum are
/// skipped. Progress and download speed are shown with live progress bars.
///
/// On Windows, once the download succeeds, launcher shortcuts are created (see
/// [`create_shortcuts`]). When `skip_create_shortcut` is set, the desktop and
/// Start Menu shortcuts are skipped, but the one next to the cmsdl binary is
/// still created.
#[allow(clippy::too_many_arguments)]
pub fn download_client(
    target_dir: &Path,
    wz_only: bool,
    filter: Option<&crate::filter::FileFilter>,
    allow_insecure: bool,
    proxy: Option<&str>,
    build: Option<BuildSelection>,
    purge_wz_files: bool,
    prefetched: Option<(u32, String)>,
) -> Result<()> {
    // A shared HTTP agent with a read timeout, so a connection that stops
    // delivering data surfaces as an error (instead of hanging forever) and can
    // be resumed from its current byte offset with a freshly-signed URL. The
    // same agent is reused for the control/list metadata requests.
    let agent = crate::net::agent_builder(allow_insecure, proxy)
        .timeout_read(STALL_TIMEOUT)
        .timeout_connect(CONNECT_TIMEOUT)
        .build();

    // Show the scanning status while the latest build is discovered (GUI mode).
    crate::progress::dl_scanning();

    // Step 1: obtain the challenge code and keep it for the whole session.
    let challenge = get_challenge_key(&agent).context("failed to obtain challenge code")?;

    // Step 2: resolve the build number (discover the latest, or use the one
    // provided via --build), then fetch its file list. A manifest fetched from
    // the backup mirror (`--use-backup`) replaces the official fetch.
    let (number, contents) = match prefetched {
        Some((number, contents)) => (number, contents),
        None => {
            if build.is_none() {
                println!("scanning for the latest build version...");
            }
            fetch_build_and_contents(&agent, &challenge, build)?
        }
    };

    let mut lines = contents.lines().filter(|l| !l.trim().is_empty());
    let header = lines.next().context("client file list is empty")?;

    // Step 4: version number, and step 6: domain + base path.
    let version = header
        .rsplit('|')
        .next()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| anyhow!("missing version in client file list header"))?
        .trim()
        .to_owned();
    let (domain, base_path) = parse_header_location(header)?;

    // Step 3: parse every remaining entry (before printing, so we can check
    // for LocalVersion3.xml to display the version view).
    // TODO: temporary cap for testing; uncomment to limit the number of files.
    // const MAX_FILES_FOR_TESTING: usize = 100;
    let entries: Vec<FileEntry> = lines
        // .take(MAX_FILES_FOR_TESTING)
        .map(parse_entry)
        .collect::<Result<_>>()?;

    // Try to obtain the display version view (e.g. "V226.2") for the banner
    // and for later use when writing LocalVersion3.xml.
    let version_view = if entries.iter().any(|e| {
        e.file_location == "mxd/" && e.file_name.eq_ignore_ascii_case("LocalVersion3.xml")
    }) {
        fetch_local_version_xml_view(&agent, &challenge, &version, &contents).unwrap_or_default()
    } else {
        fetch_version_view_for(&agent, &version).unwrap_or_default()
    };
    let view_display = if version_view.is_empty() {
        format!("(build {number})")
    } else {
        format!("({version_view}, build {number})")
    };
    println!("latest version: {version} {view_display}; starting download.");

    // Purge stray files in the region's data directory before downloading
    // (full manifest, pre-filter).
    if purge_wz_files {
        crate::progress::dl_purging();
        purge_junk_dirs(&target_dir.join(config().data_dir))?;
        purge_data_files(target_dir, &entries)?;
    }

    // When `--download-wz-only` is set, keep only the data files (paths under
    // `<data_dir>/Data`). The published paths use backslashes, but `file_location`
    // is already normalized to forward slashes.
    let entries: Vec<FileEntry> = if wz_only {
        let dd = config().data_dir;
        let kept: Vec<FileEntry> = entries
            .into_iter()
            .filter(|e| {
                e.file_location
                    .to_ascii_lowercase()
                    .starts_with(&format!("{}/data/", dd.to_ascii_lowercase()))
            })
            .collect();
        println!(
            "Limiting download to {} WZ file(s) under {}/Data.",
            kept.len(),
            dd
        );
        kept
    } else {
        entries
    };

    // Apply the user-supplied path filter, if any.
    let entries: Vec<FileEntry> = if let Some(f) = filter {
        let kept: Vec<FileEntry> = entries
            .into_iter()
            .filter(|e| {
                let path = format!("{}{}", e.file_location, e.file_name);
                f.matches(&path)
            })
            .collect();
        println!("Filter applied: {} file(s) match.", kept.len());
        kept
    } else {
        entries
    };

    let total_bytes: u64 = entries.iter().map(|e| e.file_size).sum();
    let total_files = entries.len();

    // Display version for the GUI banner (e.g. "V226.1"), falling back to the
    // raw client version when the view is unavailable.
    let version_display = if version_view.is_empty() {
        version.clone()
    } else {
        version_view.clone()
    };
    crate::progress::dl_begin(config().region_label, &version_display, total_files, total_bytes);

    // Progress bars: one overall bar plus one reusable bar per worker. In GUI
    // download mode the console bars are hidden (the window shows progress).
    let mp = MultiProgress::new();
    if crate::progress::dl_active() {
        mp.set_draw_target(ProgressDrawTarget::hidden());
    }
    let total_pb = mp.add(ProgressBar::new(total_bytes));
    total_pb.set_style(
        ProgressStyle::with_template(
            "{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] \
             {bytes}/{total_bytes} ({binary_bytes_per_sec}, ETA {eta})",
        )
        .unwrap()
        .progress_chars("=>-"),
    );
    total_pb.enable_steady_tick(Duration::from_millis(120));
    let mut _taskbar = crate::taskprogress::watch(total_pb.clone(), total_bytes);

    // Shared count of completed files, mirrored to the GUI download reporter by
    // a background monitor (inert in console mode).
    let done_files = std::sync::Arc::new(AtomicUsize::new(0));
    let mut _dl_mon = crate::gui_downloader::watch_download(total_pb.clone(), done_files.clone());

    let worker_bars: Vec<ProgressBar> = (0..PARALLEL_FILES)
        .map(|_| {
            let pb = mp.add(ProgressBar::new(0));
            pb.set_style(
                ProgressStyle::with_template(
                    "  [{bar:25.green/white}] {bytes:>10}/{total_bytes:>10} \
                     ({binary_bytes_per_sec:>11}) {wide_msg}",
                )
                .unwrap()
                .progress_chars("=>-"),
            );
            pb.enable_steady_tick(Duration::from_millis(120));
            pb
        })
        .collect();

    let counter = AtomicUsize::new(0);
    let downloaded = AtomicUsize::new(0);
    let skipped = AtomicUsize::new(0);
    let failures: Mutex<Vec<String>> = Mutex::new(Vec::new());

    std::thread::scope(|scope| {
        // Shared borrows for all workers (references are Copy).
        let entries = &entries;
        let counter = &counter;
        let downloaded = &downloaded;
        let skipped = &skipped;
        let done_files = &done_files;
        let failures = &failures;
        let total_pb = &total_pb;
        let agent = &agent;
        let challenge = challenge.as_str();
        let version = version.as_str();
        let domain = domain.as_str();
        let base_path = base_path.as_str();

        for bar in worker_bars.iter().cloned() {
            scope.spawn(move || {
                loop {
                    let idx = counter.fetch_add(1, Ordering::Relaxed);
                    if idx >= entries.len() {
                        break;
                    }
                    let entry = &entries[idx];
                    let rel_name = format!("{}{}", entry.file_location, entry.file_name);
                    let local_path = target_dir.join(&entry.file_location).join(&entry.file_name);

                    // Skip files already present and intact.
                    if is_up_to_date(&local_path, entry).unwrap_or(false) {
                        skipped.fetch_add(1, Ordering::Relaxed);
                        done_files.fetch_add(1, Ordering::Relaxed);
                        total_pb.inc(entry.file_size);
                        continue;
                    }

                    // Step 5: obfuscated server-side name, and steps 7 & 8: a
                    // re-signable URL (each `build()` uses the current time).
                    let url = SignedUrl::new(challenge, version, domain, base_path, entry);

                    bar.set_length(entry.file_size);
                    bar.set_position(0);
                    bar.set_message(rel_name.clone());

                    // Step 9: download to <target_dir>/<file_location><file_name>.
                    match download_file(
                        &url,
                        &local_path,
                        entry.file_size,
                        SEGMENTS_PER_FILE,
                        &bar,
                        total_pb,
                        agent,
                    ) {
                        Ok(()) => {
                            downloaded.fetch_add(1, Ordering::Relaxed);
                            done_files.fetch_add(1, Ordering::Relaxed);
                            crate::progress::dl_file_done(&rel_name, entry.file_size);
                        }
                        Err(e) => {
                            failures.lock().unwrap().push(format!("{rel_name}: {e:#}"));
                        }
                    }
                }
                bar.finish_and_clear();
            });
        }
    });

    let final_bytes = total_pb.position();
    total_pb.finish_and_clear();
    _taskbar.finish();
    _dl_mon.finish();
    crate::progress::dl_update(done_files.load(Ordering::Relaxed), final_bytes);

    let downloaded = downloaded.load(Ordering::Relaxed);
    let skipped = skipped.load(Ordering::Relaxed);
    let failures = failures.into_inner().unwrap();

    let summary = format!(
        "done: {downloaded} downloaded, {skipped} already up to date, {} failed.",
        failures.len()
    );
    println!("{summary}");
    // Record the final tally in the GUI download log (no-op in console mode).
    crate::progress::dl_log(&summary);
    if !failures.is_empty() {
        for f in &failures {
            eprintln!("  failed: {f}");
        }
        bail!("{} file(s) failed to download", failures.len());
    }

    // If LocalVersion3.xml is already part of the downloaded file list, skip
    // writing our own copy to avoid overwriting the server-provided one.
    let has_local_version_xml = entries.iter().any(|e| {
        e.file_location == format!("{}/", config().data_dir) && e.file_name.eq_ignore_ascii_case("LocalVersion3.xml")
    });

    // Write a matching LocalVersion3.xml for the launcher (unless the server
    // already provides it as part of the downloaded file list, or the user
    // has specified a path filter which means this is a partial download).
    let write_xml = !has_local_version_xml && filter.is_none();
    if let Err(e) = write_local_version_xml(target_dir, &version, &version_view, write_xml) {
        eprintln!("warning: failed to write version file: {e:#}");
    }

    Ok(())
}

/// Fetch the version view string (e.g. `"V226.1"`) for a given client
/// `version` (e.g. `"0.0.0.15"`) from the patch metadata.
///
/// Returns `None` when the patch data cannot be fetched or the version is not
/// listed.
fn fetch_version_view_for(agent: &ureq::Agent, version: &str) -> Option<String> {
    fetch_version_view_for_with(agent, version, 10)
}

/// Like [`fetch_version_view_for`] with an explicit retry count.
fn fetch_version_view_for_with(
    agent: &ureq::Agent,
    version: &str,
    retries: usize,
) -> Option<String> {
    let body = http_get_text_with(agent, config().patch_data_url, retries).ok()?;
    let data: PatchData = serde_json::from_str(&body).ok()?;
    data.packages
        .iter()
        .find(|p| p.to == version)
        .map(|p| p.version_view.clone())
}

/// Write a `LocalVersion3.xml` in `<target_dir>/mxd/` recording the client
/// `version` and display `version_view`, creating the `mxd` directory if
/// needed.  When `write_xml` is false this function is a no-op.
fn write_local_version_xml(target_dir: &Path, version: &str, version_view: &str, write_xml: bool) -> Result<()> {
    if !write_xml {
        return Ok(());
    }
    let dd = config().data_dir;
    let mxd_dir = target_dir.join(dd);
    std::fs::create_dir_all(&mxd_dir)
        .with_context(|| format!("failed to create directory {}", mxd_dir.display()))?;

    let xml_path = mxd_dir.join("LocalVersion3.xml");
    let xml = format!(
        r#"<?xmlversion="1.0"encoding="utf-8"?><Root><zone5_8848_v3>{{"product_name":"zone5_8848_v3","version":{{"v":"{version}","view":"{version_view}"}}}}</zone5_8848_v3></Root>"#
    );
    std::fs::write(&xml_path, &xml)
        .with_context(|| format!("failed to write {}", xml_path.display()))?;
    println!("wrote LocalVersion3.xml to {}", xml_path.display());

    Ok(())
}

/// Create a launcher shortcut for the CMS client at `target_dir`.
///
/// Steps:
///   1. Verify `<target_dir>/mxd/MapleStory.exe` exists.
///   2. Copy cmsdl to `<target_dir>/cmsdl.exe` unless it is already there.
///   3. Choose the shortcut name by OS UI language: Simplified Chinese →
///      `"冒险岛"`; any other language → `"MapleStory CN"`.
///   4. Create a shortcut pointing at
///      `<target_dir>\cmsdl.exe cms --patch latest <target_dir> --launch-after-patching`
///      with the icon taken from `<target_dir>\mxd\MapleStory.exe`.
///   5. Place shortcuts on the desktop, Start Menu > Programs, and in `target_dir`.
#[cfg(windows)]
pub fn create_shortcut(target_dir: &Path, lrhook: bool, no_gui: bool, close_after_finishing: bool) -> Result<()> {
    // Canonicalize early so the icon path in the shortcut is absolute,
    // which works regardless of where the .lnk is placed.
    let target_dir = target_dir
        .canonicalize()
        .with_context(|| format!("failed to resolve '{}'", target_dir.display()))?;

    // Step 1: verify that the client executable exists.
    let maple_exe = target_dir.join("mxd").join("MapleStory.exe");
    if !maple_exe.exists() {
        bail!(
            "MapleStory.exe not found at '{}'; \
             ensure the client is downloaded before creating a shortcut",
            maple_exe.display()
        );
    }

    // Step 1.5: if --lrhook is requested, verify rslocalehook files exist.
    let use_lrhook = lrhook && rslocalehook_available(&target_dir);
    if lrhook && !use_lrhook {
        println!(
            "warning: --lrhook was specified but rslocalehook files are missing; \
             shortcut will launch without rslocalehook."
        );
    }

    // Step 2: copy cmsdl to target_dir if it is not already there.
    let current_exe = std::env::current_exe().context("failed to determine cmsdl binary path")?;
    let cmsdl_in_target = target_dir.join("cmsdl.exe");

    let same_dir = current_exe
        .parent()
        .and_then(|p| p.canonicalize().ok())
        .map(|p| p == target_dir)
        .unwrap_or(false);

    if !same_dir {
        println!("copying cmsdl.exe to '{}'...", target_dir.display());
        std::fs::copy(&current_exe, &cmsdl_in_target)
            .with_context(|| format!("failed to copy cmsdl to '{}'", cmsdl_in_target.display()))?;
    }

    // Step 3: choose shortcut name by OS UI language.
    let shortcut_name = if os_locale_is_simplified_chinese() {
        "冒险岛"
    } else if os_locale_is_traditional_chinese() {
        "冒險島"
    } else {
        "MapleStory CN"
    };
    let lnk_name = format!("{shortcut_name}.lnk");

    // Steps 4 & 5: create shortcuts via the Windows Shell COM API.
    run_create_shortcut_script(&target_dir, &cmsdl_in_target, &maple_exe, &lnk_name, use_lrhook, no_gui, close_after_finishing)
}

/// Directory holding the `rslocalehook` launcher and hook DLL.
pub fn rslocalehook_dir(target_dir: &Path) -> PathBuf {
    target_dir.join("rslocalehook")
}

/// Return `true` if the `rslocalehook` launcher and hook DLL exist under
/// `<target_dir>/rslocalehook/`.
pub fn rslocalehook_available(target_dir: &Path) -> bool {
    let dir = rslocalehook_dir(target_dir);
    dir.join("rslocalehook.exe").is_file() && dir.join("rslocalehook_hook.dll").is_file()
}

/// Stub for non-Windows platforms.
#[cfg(not(windows))]
pub fn create_shortcut(_target_dir: &Path, _lrhook: bool, _no_gui: bool, _close_after_finishing: bool) -> Result<()> {
    bail!("--create-shortcut is only supported on Windows")
}

/// Return `true` if the OS UI language is Simplified Chinese (zh-CN / zh-SG).
#[cfg(windows)]
fn os_locale_is_simplified_chinese() -> bool {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    hkcu.open_subkey(r"Control Panel\International")
        .and_then(|k| k.get_value::<String, _>("LocaleName"))
        .map(|locale: String| locale == "zh-CN" || locale == "zh-SG")
        .unwrap_or(false)
}

/// Return `true` if the OS UI language is Traditional Chinese (zh-TW / zh-HK).
#[cfg(windows)]
fn os_locale_is_traditional_chinese() -> bool {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    hkcu.open_subkey(r"Control Panel\International")
        .and_then(|k| k.get_value::<String, _>("LocaleName"))
        .map(|locale: String| locale == "zh-TW" || locale == "zh-HK")
        .unwrap_or(false)
}

/// Strip the `\\?\` extended-length path prefix that `Path::canonicalize()`
/// produces on Windows. The Windows Shell COM API rejects paths with this prefix.
#[cfg(windows)]
fn strip_extended_prefix(path: &Path) -> String {
    let s = path.to_string_lossy();
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_owned()
}

/// Create `.lnk` shortcut files at the desktop, Start Menu > Programs, and
/// `target_dir` using the Windows Shell COM API (`IShellLink` / `IPersistFile`).
#[cfg(windows)]
fn run_create_shortcut_script(
    target_dir: &Path,
    cmsdl_exe: &Path,
    icon_exe: &Path,
    lnk_name: &str,
    include_lrhook: bool,
    no_gui: bool,
    close_after_finishing: bool,
) -> Result<()> {
    use windows::{
        core::{Interface, PCWSTR},
        Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, IPersistFile,
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
        },
        Win32::UI::Shell::IShellLinkW,
    };

    // Encode a Rust string as a null-terminated UTF-16 buffer.
    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    // Strip the \\?\ extended-length prefix so the Shell API accepts the paths.
    let cmsdl_s      = strip_extended_prefix(cmsdl_exe);
    let target_dir_s = strip_extended_prefix(target_dir);
    let icon_s       = strip_extended_prefix(icon_exe);
    let explicit_lnk = strip_extended_prefix(&target_dir.join(lnk_name));

    // Windows paths cannot contain `"`, so no further escaping is needed.
    let lrhook_flag = if include_lrhook { " --lrhook" } else { "" };
    let nogui_flag  = if no_gui { " --no-gui" } else { "" };
    // --close-after-finishing only applies to the GUI; omit it under --no-gui.
    let close_flag  = if close_after_finishing && !no_gui { " --close-after-finishing" } else { "" };
    let args = format!(
        "cms --patch latest \"{target_dir_s}\" --launch-after-patching{lrhook_flag}{nogui_flag}{close_flag}"
    );

    let desktop  = get_shell_folder("Desktop")
        .ok_or_else(|| anyhow::anyhow!("could not determine Desktop folder path"))?;
    let programs = get_shell_folder("Programs")
        .ok_or_else(|| anyhow::anyhow!("could not determine Programs folder path"))?;

    let lnk_paths = [
        explicit_lnk,
        format!(r"{desktop}\{lnk_name}"),
        format!(r"{programs}\{lnk_name}"),
    ];

    // CLSID_ShellLink = {00021401-0000-0000-C000-000000000046}
    const CLSID_SHELL_LINK: windows::core::GUID = windows::core::GUID {
        data1: 0x0002_1401,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };

    unsafe {
        // Initialize COM for this thread; S_FALSE (already initialized) is fine.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);

        let shell_link: IShellLinkW =
            CoCreateInstance(&CLSID_SHELL_LINK, None, CLSCTX_INPROC_SERVER)
                .context("failed to create IShellLink COM object")?;

        let target_w = to_wide(&cmsdl_s);
        let args_w   = to_wide(&args);
        let wd_w     = to_wide(&target_dir_s);
        let icon_w   = to_wide(&icon_s);

        shell_link.SetPath(PCWSTR(target_w.as_ptr()))
            .context("IShellLink::SetPath failed")?;
        shell_link.SetArguments(PCWSTR(args_w.as_ptr()))
            .context("IShellLink::SetArguments failed")?;
        shell_link.SetWorkingDirectory(PCWSTR(wd_w.as_ptr()))
            .context("IShellLink::SetWorkingDirectory failed")?;
        shell_link.SetIconLocation(PCWSTR(icon_w.as_ptr()), 0)
            .context("IShellLink::SetIconLocation failed")?;

        let persist: IPersistFile = shell_link.cast()
            .context("failed to obtain IPersistFile interface")?;

        for lnk_path in &lnk_paths {
            if let Some(parent) = Path::new(lnk_path).parent() {
                std::fs::create_dir_all(parent).ok();
            }
            let lnk_w = to_wide(lnk_path);
            persist.Save(PCWSTR(lnk_w.as_ptr()), true)
                .with_context(|| format!("failed to save shortcut to '{lnk_path}'"))?;
        }
    }

    println!(
        "created shortcut '{lnk_name}' at the desktop, Start Menu, and '{}'.",
        target_dir.display()
    );
    Ok(())
}

/// Read a user shell folder path from the registry.
/// `name` is typically `"Desktop"` or `"Programs"` (Start Menu > Programs).
#[cfg(windows)]
fn get_shell_folder(name: &str) -> Option<String> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    hkcu.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders")
        .and_then(|k| k.get_value::<String, _>(name))
        .ok()
}

/// Delete junk directories at the root of `target_dir` that are left behind by
/// launchers: directories whose name ends with `.$$$`, and directories with
/// short random-looking 8.3 names (e.g. `vkoa9asd.qwv`). 
///
/// Directories ends with `.$$$` were generated by the legacy MS patcher, and
/// directories with random 8.3 names were generated by the WzComparerR2 patcher.
/// Sometimes, these directories are left behind after patching, 
/// and they can be safely deleted.
pub(crate) fn purge_junk_dirs(target_dir: &Path) -> Result<()> {
    let dd = config().data_dir;
    let protected: &[&str] = &[dd, config().data_subdir, "Data", "patchdata"];

    let entries: Vec<_> = match std::fs::read_dir(target_dir) {
        Ok(iter) => iter.filter_map(|e| e.ok()).collect(),
        Err(_) => return Ok(()),
    };

    let mut removed = 0usize;
    for entry in &entries {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if protected.iter().any(|p| p.eq_ignore_ascii_case(name)) {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".$$$") || is_junk_83_dir(&lower) {
            std::fs::remove_dir_all(&path).with_context(|| {
                format!("failed to remove junk directory {}", path.display())
            })?;
            removed += 1;
        }
    }

    if removed > 0 {
        println!(
            "removed {removed} director(ies) created by legacy patcher at '{}'.",
            target_dir.display()
        );
    }

    Ok(())
}

/// Return `true` if `name` looks like a random 8.3 directory name (e.g.
/// `vkoa9asd.qwv`): exactly 8 alphanumeric chars, a dot, then 3 alphanumeric
/// chars.
fn is_junk_83_dir(name: &str) -> bool {
    if let Some((base, ext)) = name.split_once('.') {
        base.len() == 8
            && ext.len() == 3
            && base.chars().all(|c| c.is_ascii_alphanumeric())
            && ext.chars().all(|c| c.is_ascii_alphanumeric())
    } else {
        false
    }
}

/// Delete files under `<target_dir>/<data_dir>/<data_subdir>/` that are not
/// listed in `entries`.
///
/// `entries` should be the full (unfiltered) list parsed from the client file
/// list. Only the region's data directory (e.g. `<target_dir>/mxd/Data/` for CMS
/// or `<target_dir>/mxdclassic/Maplestory_Classic_Data/` for CMS CW) is
/// examined; files outside it are left untouched.
fn purge_data_files(target_dir: &Path, entries: &[FileEntry]) -> Result<()> {
    purge_data_files_in(
        target_dir,
        config().data_dir,
        config().data_subdir,
        entries,
    )
}

/// Implementation of [`purge_data_files`] with the data directory names passed
/// explicitly, so it can be unit-tested without relying on the global config.
fn purge_data_files_in(
    target_dir: &Path,
    data_dir_name: &str,
    data_subdir: &str,
    entries: &[FileEntry],
) -> Result<()> {
    let data_dir = target_dir.join(data_dir_name).join(data_subdir);
    if !data_dir.is_dir() {
        return Ok(());
    }

    // Build the set of expected paths (forward slashes, relative to target_dir).
    let prefix = format!(
        "{}/{}/",
        data_dir_name.to_ascii_lowercase(),
        data_subdir.to_ascii_lowercase()
    );
    let expected: std::collections::HashSet<String> = entries
        .iter()
        .map(|e| format!("{}{}", e.file_location, e.file_name))
        .filter(|p| p.to_ascii_lowercase().starts_with(&prefix))
        .collect();

    let mut deleted = 0usize;
    purge_dir_recursive(
        &data_dir,
        &expected,
        &data_dir,
        data_dir_name,
        data_subdir,
        &mut deleted,
    )?;

    if deleted > 0 {
        plog!(
            "purged {deleted} stray file(s) from '{}'.",
            data_dir.display()
        );
    } else {
        plog!("no stray files in '{}'.", data_dir.display());
    }

    Ok(())
}

/// Recursively walk `dir`, deleting any file whose path (relative to
/// `data_dir`, forward-slash, prepended with `<data_dir_name>/<data_subdir>/`)
/// is absent from `expected`. Empty subdirectories are removed after their
/// children have been processed.
fn purge_dir_recursive(
    dir: &Path,
    expected: &std::collections::HashSet<String>,
    data_dir: &Path,
    data_dir_name: &str,
    data_subdir: &str,
    deleted: &mut usize,
) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            purge_dir_recursive(&path, expected, data_dir, data_dir_name, data_subdir, deleted)?;
        } else {
            let rel = path
                .strip_prefix(data_dir)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            // Never purge resume sidecar files.
            if rel.to_ascii_lowercase().ends_with(".cmsdl") {
                continue;
            }
            let manifest_key = format!("{data_dir_name}/{data_subdir}/{rel}");
            if !expected.contains(&manifest_key) {
                std::fs::remove_file(&path).with_context(|| {
                    format!("failed to delete stray file {}", path.display())
                })?;
                *deleted += 1;
            }
        }
    }

    // Remove the directory itself if it is now empty (but never the root data_dir).
    if dir != data_dir {
        let _ = std::fs::remove_dir(dir);
    }

    Ok(())
}

/// Fetch the latest client manifest and purge stray files from the region's
/// data directory (e.g. `<target_dir>/mxd/Data/` for CMS or
/// `<target_dir>/mxdclassic/Maplestory_Classic_Data/` for CMS CW).
///
/// Used after patching to clean up files that are no longer referenced by the
/// latest full client index.
pub fn purge_wz_files_after_patch(
    target_dir: &Path,
    allow_insecure: bool,
    proxy: Option<&str>,
) -> Result<()> {
    let agent = crate::net::agent(allow_insecure, proxy);
    let challenge = get_challenge_key(&agent).context("failed to obtain challenge code")?;
    crate::progress::purging();
    plog!("purging stray WZ files not in the latest manifest...");
    let number =
        discover_latest_client_number_with(&agent, &challenge).context("failed to discover latest build")?;
    let utc8_time = get_current_utc8_time();
    let url = build_signed_url(&challenge, utc8_time, &client_file_list_path(number));
    let contents =
        http_get_text(&agent, &url).context("failed to download client file list for purge")?;

    purge_wz_files_with_manifest(target_dir, &contents)
}

/// Purge stray files using an already-fetched client file list.
///
/// Used by `--patch --use-backup`, where the manifest comes from a backup
/// mirror instead of the origin server.
pub(crate) fn purge_wz_files_with_manifest(target_dir: &Path, contents: &str) -> Result<()> {
    let mut lines = contents.lines().filter(|l| !l.trim().is_empty());
    let _header = lines.next().context("client file list is empty")?;
    let entries: Vec<FileEntry> = lines.map(parse_entry).collect::<Result<_>>()?;

    purge_junk_dirs(&target_dir.join(config().data_dir))?;
    purge_data_files(target_dir, &entries)
}

/// Builds a freshly-signed download URL for a single client file on demand.
///
/// The signature embeds a `yyyyMMddHHmm` timestamp, so a URL can expire or stop
/// serving data. Calling [`SignedUrl::build`] again produces a URL signed for
/// the current time, which is used to resume a stalled download from its
/// current byte offset.
struct SignedUrl<'a> {
    challenge: &'a str,
    domain: &'a str,
    base_path: &'a str,
    file_location: &'a str,
    obf_name: String,
}

impl<'a> SignedUrl<'a> {
    fn new(
        challenge: &'a str,
        version: &str,
        domain: &'a str,
        base_path: &'a str,
        entry: &'a FileEntry,
    ) -> Self {
        SignedUrl {
            challenge,
            domain,
            base_path,
            file_location: &entry.file_location,
            obf_name: obfuscated_file_name(version, &entry.raw_path),
        }
    }

    /// Produce a URL signed for the current UTC+8 time.
    fn build(&self) -> String {
        let file_time = get_current_utc8_time();
        let signature_input = format!(
            "{}{file_time}{}/{}{}",
            self.challenge, self.base_path, self.file_location, self.obf_name
        );
        let signature = md5_hex(&signature_input);
        format!(
            "{}/{file_time}/{signature}{}/{}{}",
            self.domain, self.base_path, self.file_location, self.obf_name
        )
    }
}

/// Download `url` to `dest`, using parallel byte-range segments for large files.
///
/// When a `.cmsdl` sidecar file exists next to `dest` and `dest` itself is
/// present with the expected size, the download is resumed from the saved
/// per-segment byte offsets (shifted back by 16 bytes for safety).  On
/// success the sidecar file is deleted.
fn download_file(
    url: &SignedUrl,
    dest: &Path,
    size: u64,
    max_segments: usize,
    pb: &ProgressBar,
    total: &ProgressBar,
    agent: &ureq::Agent,
) -> Result<()> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create directory {}", parent.display()))?;
    }

    let segments = effective_segments(size, max_segments);
    if segments <= 1 || !supports_ranges(&url.build(), agent) {
        // Single-threaded path: remove any stale progress file then download.
        let _ = std::fs::remove_file(crate::resume::progress_path(dest));
        return download_single(url, dest, pb, total, agent);
    }

    // --- Determine ranges: resume from saved progress or start fresh. ---
    let progress_path = crate::resume::progress_path(dest);
    let saved_opt = crate::resume::read_progress(&progress_path)
        .filter(|_| dest.exists())
        .filter(|_| dest.metadata().map_or(false, |m| m.len() == size));

    let ranges: Vec<(u64, u64)>;
    let progress: crate::resume::FileProgress;

    if let Some(saved) = saved_opt
        .and_then(|s| crate::resume::build_resume_ranges(&s, size).map(|(r, pre)| (s, r, pre)))
    {
        let (saved_segs, resume_ranges, pre_completed) = saved;
        // Fast-forward progress bars for the bytes already on disk.
        pb.inc(pre_completed);
        total.inc(pre_completed);
        // Reuse the existing (pre-allocated) destination file.
        progress = crate::resume::FileProgress::from_saved(dest, &saved_segs, &resume_ranges)
            .with_context(|| format!("failed to write progress file {}", progress_path.display()))?;
        ranges = resume_ranges;
    } else {
        // Fresh download: pre-allocate the destination file.
        {
            let file = std::fs::File::create(dest)
                .with_context(|| format!("failed to create file {}", dest.display()))?;
            file.set_len(size)
                .with_context(|| format!("failed to size file {}", dest.display()))?;
        }
        let fresh_ranges = compute_ranges(size, segments);
        progress = crate::resume::FileProgress::new(dest, &fresh_ranges)
            .with_context(|| format!("failed to create progress file {}", progress_path.display()))?;
        ranges = fresh_ranges;
    }

    let mut first_err: Option<anyhow::Error> = None;

    std::thread::scope(|scope| {
        let progress = &progress;
        let handles: Vec<_> = ranges
            .iter()
            .enumerate()
            .map(|(slot, &(start, end))| {
                scope.spawn(move || {
                    download_range(url, dest, start, end, pb, total, agent, progress, slot)
                })
            })
            .collect();

        for handle in handles {
            match handle.join() {
                Ok(Ok(())) => {}
                Ok(Err(e)) => {
                    if first_err.is_none() {
                        first_err = Some(e);
                    }
                }
                Err(_) => {
                    if first_err.is_none() {
                        first_err = Some(anyhow!("a download segment thread panicked"));
                    }
                }
            }
        }
    });

    match first_err {
        Some(e) => Err(e),
        None => {
            progress.delete();
            Ok(())
        }
    }
}

/// Download a byte range `[start, end]` of `url` into `dest`, resuming from the
/// current offset (with a freshly-signed URL) whenever the connection stalls.
fn download_range(
    url: &SignedUrl,
    dest: &Path,
    start: u64,
    end: u64,
    pb: &ProgressBar,
    total: &ProgressBar,
    agent: &ureq::Agent,
    progress: &crate::resume::FileProgress,
    slot: usize,
) -> Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .open(dest)
        .with_context(|| format!("failed to open {}", dest.display()))?;

    let mut pos = start;
    let mut stalls = 0usize;

    while pos <= end {
        let before = pos;
        // Re-sign the URL for the current time and resume from `pos`.
        let signed = url.build();
        let _ = stream_segment(agent, &signed, &mut file, &mut pos, end, pb, total, progress, slot);

        // Record progress at every reconnect boundary (coarse-grained safety net).
        progress.update(slot, pos);

        if pos > end {
            return Ok(());
        }

        // The range did not complete: either a stall/timeout or an early EOF.
        if pos > before {
            stalls = 0; // progress was made, so reset the stall counter
        } else {
            stalls += 1;
            if stalls > MAX_STALL_RETRIES {
                bail!(
                    "download stalled with no progress after {MAX_STALL_RETRIES} retries \
                     (no data for {}s)",
                    STALL_TIMEOUT.as_secs()
                );
            }
        }
        std::thread::sleep(RESUME_BACKOFF);
    }

    Ok(())
}

/// Stream a range request from `*pos` to `end` into `file`, advancing `*pos` and
/// both progress bars as bytes arrive. Returns `Ok(())` on a clean end of
/// stream and `Err` on any I/O error (including a stall read timeout); in both
/// cases `*pos` reflects exactly how many bytes were written.
///
/// Progress is flushed to `progress` every [`crate::resume::PROGRESS_FLUSH_INTERVAL`]
/// bytes so that an interruption loses at most one flush interval of work.
fn stream_segment(
    agent: &ureq::Agent,
    url: &str,
    file: &mut std::fs::File,
    pos: &mut u64,
    end: u64,
    pb: &ProgressBar,
    total: &ProgressBar,
    progress: &crate::resume::FileProgress,
    slot: usize,
) -> Result<()> {
    let resp = agent
        .get(url)
        .set("Range", &format!("bytes={}-{end}", *pos))
        .call()
        .context("HTTP range request failed")?;
    let mut reader = resp.into_reader();

    file.seek(SeekFrom::Start(*pos))
        .with_context(|| "failed to seek before resuming")?;

    let mut buf = [0u8; 64 * 1024];
    let mut since_flush: u64 = 0;
    loop {
        let n = reader.read(&mut buf).context("failed to read response body")?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).context("failed to write to disk")?;
        *pos += n as u64;
        since_flush += n as u64;
        pb.inc(n as u64);
        total.inc(n as u64);
        if since_flush >= crate::resume::PROGRESS_FLUSH_INTERVAL {
            progress.update(slot, *pos);
            since_flush = 0;
        }
    }
    Ok(())
}

/// Download the whole of `url` into `dest` in a single stream, retrying from the
/// start (with a freshly-signed URL) whenever the connection stalls. Used for
/// small files and servers that do not honour range requests.
fn download_single(
    url: &SignedUrl,
    dest: &Path,
    pb: &ProgressBar,
    total: &ProgressBar,
    agent: &ureq::Agent,
) -> Result<()> {
    let mut stalls = 0usize;

    loop {
        let mut written = 0u64;
        let result = (|| -> Result<()> {
            let resp = agent.get(&url.build()).call().context("HTTP request failed")?;
            let mut reader = resp.into_reader();
            let mut file = std::fs::File::create(dest)
                .with_context(|| format!("failed to create file {}", dest.display()))?;

            let mut buf = [0u8; 64 * 1024];
            loop {
                let n = reader.read(&mut buf).context("failed to read response body")?;
                if n == 0 {
                    break;
                }
                file.write_all(&buf[..n]).context("failed to write to disk")?;
                written += n as u64;
                pb.inc(n as u64);
                total.inc(n as u64);
            }
            Ok(())
        })();

        match result {
            Ok(()) => return Ok(()),
            Err(e) => {
                stalls += 1;
                if stalls > MAX_STALL_RETRIES {
                    return Err(e.context(format!(
                        "download stalled, giving up after {MAX_STALL_RETRIES} retries"
                    )));
                }
                // Roll back the progress counted by this failed attempt, since
                // the next attempt restarts the file from the beginning.
                total.set_position(total.position().saturating_sub(written));
                pb.set_position(pb.position().saturating_sub(written));
                std::thread::sleep(RESUME_BACKOFF);
            }
        }
    }
}

/// Decide how many segments to use for a file of the given size.
fn effective_segments(size: u64, max_segments: usize) -> usize {
    if max_segments <= 1 || size == 0 {
        return 1;
    }
    let by_size = (size / MIN_SEGMENT_SIZE).max(1) as usize;
    by_size.min(max_segments).max(1)
}

/// Split `size` bytes into `segments` contiguous inclusive `[start, end]` ranges.
fn compute_ranges(size: u64, segments: usize) -> Vec<(u64, u64)> {
    let segments = segments.max(1) as u64;
    let chunk = size / segments;
    let mut ranges = Vec::with_capacity(segments as usize);
    let mut start = 0u64;
    for i in 0..segments {
        let end = if i == segments - 1 {
            size - 1
        } else {
            start + chunk - 1
        };
        ranges.push((start, end));
        start = end + 1;
    }
    ranges
}

/// Result of probing a single file on the download server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SniffResult {
    /// File size in bytes.
    pub size: u64,
    /// `Last-Modified` header, when the server sent one.
    pub last_modified: Option<String>,
}

/// Check whether `file` (e.g. `mxd/Data/Base/Base.wz`) exists on the download
/// server for `build`/`version`, without downloading it.
///
/// The URL is derived from the configured host, the build number and the
/// version alone (the client file list is not used). The file is requested
/// with a one-byte range. Returns
/// `Ok(None)` when the server answers 403/404.
pub(crate) fn sniff_file(
    agent: &ureq::Agent,
    challenge: &str,
    build: u32,
    version: &str,
    file: &str,
) -> Result<Option<SniffResult>> {
    // The base path and host follow a fixed pattern, so the build's file list
    // is not needed.
    let domain = config().download_host;
    let base_path = format!("{}{build}", config().client_file_list_path_prefix);

    let raw_path = file.trim().trim_start_matches(['/', '\\']).replace('/', "\\");
    let forward = raw_path.replace('\\', "/");
    let location = match forward.rfind('/') {
        Some(i) => &forward[..=i],
        None => "",
    };
    let path = format!(
        "{base_path}/{location}{}",
        obfuscated_file_name(version, &raw_path)
    );

    let url = build_signed_url_for_host(domain, challenge, get_current_utc8_time(), &path);
    let resp = match agent.get(&url).set("Range", "bytes=0-0").call() {
        Ok(r) => r,
        Err(ureq::Error::Status(403, _)) | Err(ureq::Error::Status(404, _)) => return Ok(None),
        Err(e) => return Err(anyhow!("request failed: {e}")),
    };

    let last_modified = resp.header("Last-Modified").map(str::to_owned);
    let size = if resp.status() == 206 {
        resp.header("Content-Range")
            .and_then(|v| v.rsplit('/').next())
            .and_then(|v| v.trim().parse::<u64>().ok())
    } else {
        resp.header("Content-Length").and_then(|v| v.trim().parse::<u64>().ok())
    }
    .ok_or_else(|| anyhow!("server did not report the file size"))?;

    Ok(Some(SniffResult { size, last_modified }))
}
/// Probe whether the server honours HTTP range requests for `url`.
fn supports_ranges(url: &str, agent: &ureq::Agent) -> bool {
    match agent.get(url).set("Range", "bytes=0-0").call() {
        Ok(resp) => resp.status() == 206,
        Err(_) => false,
    }
}

/// Download specific files (identified by their published backslash paths, e.g.
/// `mxd\Data\Base\Base.wz`) from the latest full client index, overwriting any
/// existing copies under `target_dir`.
///
/// Convenience wrapper around [`replace_files_from_build`] that discovers the
/// newest available build number automatically.
///
/// Returns the list of requested paths that could not be found or downloaded.
pub(crate) fn replace_files_from_latest(
    target_dir: &Path,
    rel_paths: &[String],
    allow_insecure: bool,
    proxy: Option<&str>,
) -> Result<Vec<String>> {
    let agent = crate::net::agent_builder(allow_insecure, proxy)
        .timeout_read(STALL_TIMEOUT)
        .timeout_connect(CONNECT_TIMEOUT)
        .build();

    let challenge = get_challenge_key(&agent).context("failed to obtain challenge code")?;
    plog!("scanning for the latest build version...");
    let number = discover_latest_client_number_with(&agent, &challenge)?;
    replace_files_from_build(target_dir, rel_paths, number, &agent, &challenge)
}

/// Fetch the mirrored manifest whose header version equals `version`.
///
/// Builds are probed newest first; mirrors that cannot serve a build are
/// skipped with a warning. This is used by `--patch --use-backup` so corrupted
/// files are repaired with the exact target build even when the origin server
/// no longer publishes that build's file list.
pub(crate) fn backup_manifest_for_version(
    region: Region,
    version: &str,
    allow_insecure: bool,
    proxy: Option<&str>,
) -> Result<(u32, String)> {
    let builds = crate::backup::available_builds(region, allow_insecure, proxy)?;
    pick_manifest_for_version(&builds, version, |number| {
        crate::backup::fetch_client_file_list(region, number, allow_insecure, proxy)
    })?
    .ok_or_else(|| {
        anyhow!(
            "no mirrored build publishes version {version} for region '{}'; \
             cannot repair corrupted files from the backup manifest",
            region.code()
        )
    })
}

/// Return the newest build whose manifest header carries `version`.
fn pick_manifest_for_version(
    builds: &[u32],
    version: &str,
    mut fetch: impl FnMut(u32) -> Result<String>,
) -> Result<Option<(u32, String)>> {
    let mut newest_first = builds.to_vec();
    newest_first.sort_unstable_by(|a, b| b.cmp(a));
    for number in newest_first {
        match fetch(number) {
            Ok(contents) => {
                if manifest_header_version(&contents) == Some(version) {
                    return Ok(Some((number, contents)));
                }
            }
            Err(e) => crate::diagln!("warning: cannot read mirrored build {number}: {e:#}"),
        }
    }
    Ok(None)
}

/// Version string of a client file list header (`<url>|<product_id>|<version>`).
pub(crate) fn manifest_header_version(contents: &str) -> Option<&str> {
    contents
        .lines()
        .next()?
        .rsplit('|')
        .next()
        .map(str::trim)
        .filter(|version| !version.is_empty())
}

/// Download specific files from the full client index of a given build
/// `number`, overwriting any existing copies under `target_dir`.
///
/// The build's `client_all_files_list.dat` is fetched, and each requested path
/// is matched by its `raw_path` and downloaded via its obfuscated, signed URL.
///
/// Downloads run with up to [`PARALLEL_FILES`] files in flight concurrently,
/// each file fetched in up to [`SEGMENTS_PER_FILE`] parallel byte-range
/// segments with per-segment stall detection and re-signed resume.
///
/// Returns the list of requested paths that could not be found or downloaded.
pub(crate) fn replace_files_from_build(
    target_dir: &Path,
    rel_paths: &[String],
    number: u32,
    agent: &ureq::Agent,
    challenge: &str,
) -> Result<Vec<String>> {
    let list_time = get_current_utc8_time();
    let list_url = build_signed_url(challenge, list_time, &client_file_list_path(number));
    let contents =
        http_get_text(agent, &list_url).context("failed to download client file list")?;
    replace_files_from_manifest_with(
        target_dir,
        rel_paths,
        &contents,
        &format!("build {number}"),
        agent,
        challenge,
    )
}

/// Repair files using a manifest that was fetched elsewhere (e.g. from a
/// backup mirror).
///
/// `number` is the build the manifest describes and is only used for logging.
pub(crate) fn replace_files_from_manifest(
    target_dir: &Path,
    rel_paths: &[String],
    number: u32,
    contents: &str,
    allow_insecure: bool,
    proxy: Option<&str>,
) -> Result<Vec<String>> {
    let agent = crate::net::agent_builder(allow_insecure, proxy)
        .timeout_read(STALL_TIMEOUT)
        .timeout_connect(CONNECT_TIMEOUT)
        .build();
    let challenge = get_challenge_key(&agent).context("failed to obtain challenge code")?;
    replace_files_from_manifest_with(
        target_dir,
        rel_paths,
        contents,
        &format!("mirrored build {number}"),
        &agent,
        &challenge,
    )
}

/// Download the requested files listed in `contents` (a `client_all_files_list.dat`).
fn replace_files_from_manifest_with(
    target_dir: &Path,
    rel_paths: &[String],
    contents: &str,
    source: &str,
    agent: &ureq::Agent,
    challenge: &str,
) -> Result<Vec<String>> {
    let mut lines = contents.lines().filter(|l| !l.trim().is_empty());
    let header = lines.next().context("client file list is empty")?;
    let version = header
        .rsplit('|')
        .next()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| anyhow!("missing version in client file list header"))?
        .trim()
        .to_owned();
    let (domain, base_path) = parse_header_location(header)?;

    // Index entries by their published path, normalized to backslashes so it
    // matches the patch manifest's keys.
    let mut by_path: std::collections::HashMap<String, FileEntry> = std::collections::HashMap::new();
    for line in lines {
        let entry = parse_entry(line)?;
        by_path.insert(entry.raw_path.replace('/', "\\"), entry);
    }

    // Resolve each requested path to its index entry. Paths missing from the
    // index are recorded as failures up front and never dispatched.
    let mut work: Vec<(&str, &FileEntry)> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    for rel in rel_paths {
        let key = rel.replace('/', "\\");
        match by_path.get(&key) {
            Some(entry) => work.push((rel.as_str(), entry)),
            None => failed.push(rel.clone()),
        }
    }

    if work.is_empty() {
        return Ok(failed);
    }

    let workers = PARALLEL_FILES.min(work.len()).max(1);
    plog!(
        "repairing {} file(s) from {source} ({version}) \
         using {workers} threads x up to {SEGMENTS_PER_FILE} segments each...",
        work.len()
    );
    let total_bytes_all: u64 = work.iter().map(|(_, e)| e.file_size).sum();
    crate::progress::begin_repair(work.len(), total_bytes_all);

    // Live progress: one overall bar plus one reusable bar per worker, matching
    // the regular client download. Each file is fetched with up to
    // [`SEGMENTS_PER_FILE`] parallel byte-range segments, and every segment
    // resumes itself from its saved offset on a stall (see `download_file`).
    let total_bytes: u64 = work.iter().map(|(_, e)| e.file_size).sum();
    let mp = MultiProgress::new();
    if crate::progress::active() {
        mp.set_draw_target(ProgressDrawTarget::hidden());
    }
    let total_pb = mp.add(ProgressBar::new(total_bytes));
    total_pb.set_style(
        ProgressStyle::with_template(
            "{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] \
             {bytes}/{total_bytes} ({binary_bytes_per_sec}, ETA {eta})",
        )
        .unwrap()
        .progress_chars("=>-"),
    );
    total_pb.enable_steady_tick(Duration::from_millis(120));

    let worker_bars: Vec<ProgressBar> = (0..workers)
        .map(|_| {
            let pb = mp.add(ProgressBar::new(0));
            pb.set_style(
                ProgressStyle::with_template(
                    "  [{bar:25.green/white}] {bytes:>10}/{total_bytes:>10} \
                     ({binary_bytes_per_sec:>11}) {wide_msg}",
                )
                .unwrap()
                .progress_chars("=>-"),
            );
            pb.enable_steady_tick(Duration::from_millis(120));
            pb
        })
        .collect();

    let counter = AtomicUsize::new(0);
    let completed = AtomicUsize::new(0);
    let failures: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let work_len = work.len();

    std::thread::scope(|scope| {
        // Shared borrows for all workers (references are Copy).
        let work = &work;
        let counter = &counter;
        let completed = &completed;
        let failures = &failures;
        let total_pb = &total_pb;
        let agent = &agent;
        let challenge = challenge;
        let version = version.as_str();
        let domain = domain.as_str();
        let base_path = base_path.as_str();

        for bar in worker_bars.iter().cloned() {
            scope.spawn(move || {
                loop {
                    let idx = counter.fetch_add(1, Ordering::Relaxed);
                    if idx >= work.len() {
                        break;
                    }
                    let (rel, entry) = work[idx];
                    let local_path =
                        target_dir.join(&entry.file_location).join(&entry.file_name);
                    let url = SignedUrl::new(challenge, version, domain, base_path, entry);

                    bar.set_length(entry.file_size);
                    bar.set_position(0);
                    bar.set_message(rel.to_owned());

                    if let Err(e) = download_file(
                        &url,
                        &local_path,
                        entry.file_size,
                        SEGMENTS_PER_FILE,
                        &bar,
                        total_pb,
                        agent,
                    ) {
                        plog!("    failed to repair {rel}: {e:#}");
                        failures.lock().unwrap().push(rel.to_owned());
                    }
                    let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
                    crate::progress::repair_progress(
                        done, work_len, rel, total_pb.position(),
                    );
                }
                bar.finish_and_clear();
            });
        }
    });

    total_pb.finish_and_clear();

    failed.extend(failures.into_inner().unwrap());
    Ok(failed)
}

/// Download specific files from a full client index identified by its version
/// string (e.g. `"0.0.0.20"`), overwriting any existing copies under
/// `target_dir`.
///
/// Searches backwards from the latest known build to locate a build whose
/// file-list header matches `version`. When no build in the live client list
/// publishes that version (for example a build hidden from the origin server),
/// the launcher's default client list is checked as well. If neither matches,
/// the function returns an error.
///
/// Returns the list of requested paths that could not be found or downloaded.
pub(crate) fn replace_files_from_version(
    target_dir: &Path,
    rel_paths: &[String],
    version: &str,
    allow_insecure: bool,
    proxy: Option<&str>,
) -> Result<Vec<String>> {
    let agent = crate::net::agent_builder(allow_insecure, proxy)
        .timeout_read(STALL_TIMEOUT)
        .timeout_connect(CONNECT_TIMEOUT)
        .build();

    let challenge = get_challenge_key(&agent).context("failed to obtain challenge code")?;
    plog!("searching for build matching version {version}...");

    let live = find_build_for_version(&agent, &challenge, version);
    if let Ok(Some(number)) = &live {
        plog!("found build {number} for version {version}.");
        return replace_files_from_build(target_dir, rel_paths, *number, &agent, &challenge);
    }

    // Builds hidden from the live list are still published by the launcher's
    // default client list, which carries its full manifest.
    if let Some((number, contents)) = default_client_list_for_version(&agent, version) {
        plog!("found version {version} in the launcher's default build {number}.");
        return replace_files_from_manifest_with(
            target_dir,
            rel_paths,
            &contents,
            &format!("build {number}"),
            &agent,
            &challenge,
        );
    }

    match live {
        Err(e) => Err(e),
        Ok(_) => bail!("no full client build found for version {version}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Hex values taken from a real v3ctrl.xml response.
    const SERVER_LET_HEX: &str = "451a58c3de16c4d133d4d3fa8fee0e4e0de76b77a4156224ca5ea186f22db1f4af56427d5f0ee7bf6a7f96401d1890a158f26d7542d170815b5e81514a869bef8bfb131109281b0125d7904597671aa62637c5fe9bcee704d8893ac5f0f2358eb82749b08ab493d526af2fc30e0aa8d7bd1677e945483db7570957910bd5ea48";
    const CLIENT_HEX: &str = "95338a729569daf8fdce6e0734be13296679204adf31007897a615b3b43c8597ac61f6979a97254cde9e8f45355221814cc69d1d1ab6d754a16982f078baf43d74ade36c8c494992318a97a62954587e2c12fb6f1d2e6553fbb1e46b3b53af6de95b8dda496f50b85652f7cde6612af53e770959b13254c4cf1031e45d590f10";

    fn key() -> RsaPublicKey {
        public_key().unwrap()
    }

    #[test]
    fn decrypts_server_let_md5key() {
        let decrypted = decrypt_md5key(&key(), SERVER_LET_HEX).unwrap();
        assert_eq!(decrypted, "89T532jrQxUen6375E983L7758vajQSz");
    }

    #[test]
    fn decrypts_client_md5key() {
        let decrypted = decrypt_md5key(&key(), CLIENT_HEX).unwrap();
        assert_eq!(decrypted, "A9D8rTV72Fh7O8w7XPLp672657844VeS");
    }

    #[test]
    fn builds_expected_challenge_key() {
        let server_let = decrypt_md5key(&key(), SERVER_LET_HEX).unwrap();
        let client = decrypt_md5key(&key(), CLIENT_HEX).unwrap();
        let challenge = build_challenge_key(&client, &server_let).unwrap();
        assert_eq!(challenge, "A9D8rTV72Fh7O8w75E983L7758vajQSz");
    }

    #[test]
    fn parses_client_file_list_summary() {
        let contents = "https://host/path|5|0.0.0.15\n\
                        mxd\\a.dll|100|ABC\n\
                        mxd\\b.dll|250|DEF\n\
                        \n\
                        mxd\\c.dll|650|GHI\n";
        let (info, _) = parse_client_file_list_with_paths(contents).unwrap();
        assert_eq!(info.version, "0.0.0.15");
        assert_eq!(info.file_count, 3);
        assert_eq!(info.total_size, 1000);
    }

    #[test]
    fn manifest_header_version_reads_last_field() {
        assert_eq!(
            manifest_header_version("https://host/path|5|0.0.0.39\nmxd\\a|1|ABC"),
            Some("0.0.0.39")
        );
        assert_eq!(manifest_header_version(""), None);
        assert_eq!(manifest_header_version("https://host/path|5|"), None);
    }

    #[test]
    fn default_build_is_used_when_version_matches() {
        // Real header format of the launcher's initial client list.
        let contents = "https://mxdver0.jijiagames.com/v3client/build/5/8848/apppc/1256|5|0.0.0.39\n\
                        mxd\\a.dll|100|ABC\n";

        // The default build's manifest carries the version: use it.
        assert_eq!(default_build_from_client_list(contents, "0.0.0.39"), Some(1256));

        // The default build publishes a different version.
        assert_eq!(default_build_from_client_list(contents, "0.0.0.38"), None);

        // A list without a parseable build number yields nothing.
        assert_eq!(
            default_build_from_client_list("https://host/path|5|0.0.0.39\n", "0.0.0.39"),
            None
        );
        assert_eq!(default_build_from_client_list("", "0.0.0.39"), None);
    }

    #[test]
    #[ignore = "hits the live origin server"]
    fn live_default_build_matches_launcher_version() {
        let agent = crate::net::agent(false, None);
        let contents = http_get_text(&agent, config().initial_client_list_url).unwrap();
        let number = parse_client_number_from_header(&contents);
        let version = extract_version_from_header(&contents).unwrap();
        eprintln!("launcher default build: {number:?}, version: {version}");
        let found = default_client_list_for_version(&agent, &version);
        assert_eq!(found.map(|(number, _)| number), number);
        assert!(default_client_list_for_version(&agent, "0.0.0.1").is_none());
    }

    #[test]
    #[ignore = "downloads a file from the live origin server"]
    fn live_repairs_version_published_only_by_default_build() {
        let dir = std::env::temp_dir().join(format!("cmsdl_default_build_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let paths = vec!["mxd\\Data\\Skill\\AbyssExpedition\\Skill\\Skill.ini".to_string()];
        let failed = replace_files_from_version(&dir, &paths, "0.0.0.39", false, None).unwrap();
        assert!(failed.is_empty(), "failed: {failed:?}");

        let out = dir.join("mxd/Data/Skill/AbyssExpedition/Skill/Skill.ini");
        eprintln!("repaired {} bytes", std::fs::metadata(&out).unwrap().len());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn picks_newest_mirrored_build_for_version() {
        let builds = [1200, 1210, 1256];
        let (number, contents) = pick_manifest_for_version(&builds, "0.0.0.39", |number| match number {
            1256 => Ok("https://h/p|5|0.0.0.39\nmxd\\a|1|ABC".to_owned()),
            1210 => Ok("https://h/p|5|0.0.0.38\nmxd\\a|1|DEF".to_owned()),
            _ => Err(anyhow!("missing build {number}")),
        })
        .unwrap()
        .unwrap();
        assert_eq!(number, 1256);
        assert!(contents.contains("0.0.0.39"));

        // A build that cannot be fetched is skipped, not fatal.
        let builds = [1200, 1210];
        let (number, _) = pick_manifest_for_version(&builds, "0.0.0.38", |number| match number {
            1210 => Ok("https://h/p|5|0.0.0.38\nmxd\\a|1|DEF".to_owned()),
            1200 => Ok("https://h/p|5|0.0.0.37\nmxd\\a|1|GHI".to_owned()),
            _ => Err(anyhow!("missing build {number}")),
        })
        .unwrap()
        .unwrap();
        assert_eq!(number, 1210);

        // No mirror publishes the requested version.
        assert!(pick_manifest_for_version(&builds, "9.9.9.9", |_| Ok(
            "https://h/p|5|0.0.0.38\n".to_owned()
        ))
        .unwrap()
        .is_none());
    }

    #[test]
    #[ignore = "hits the live backup mirrors"]
    fn live_backup_manifest_for_version() {
        let (number, contents) =
            backup_manifest_for_version(Region::Cms, "0.0.0.39", false, None).unwrap();
        assert_eq!(manifest_header_version(&contents), Some("0.0.0.39"));
        eprintln!("0.0.0.39 -> mirrored build {number}");
    }

    #[test]
    fn parses_file_entry() {
        let entry =
            parse_entry("mxd\\Data\\Character\\Android\\Android_000.wz|236513|1CF163EDA833A9E5515494DA52057B63")
                .unwrap();
        assert_eq!(entry.raw_path, "mxd\\Data\\Character\\Android\\Android_000.wz");
        assert_eq!(entry.file_location, "mxd/Data/Character/Android/");
        assert_eq!(entry.file_name, "Android_000.wz");
        assert_eq!(entry.file_size, 236513);
        assert_eq!(entry.md5_checksum, "1CF163EDA833A9E5515494DA52057B63");
    }

    #[test]
    fn purge_targets_configured_data_subdir() {
        let root = std::env::temp_dir().join(format!("cmsdl-purge-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let data = root.join("mxdclassic").join("Maplestory_Classic_Data");
        std::fs::create_dir_all(data.join("il2cpp_data")).unwrap();
        std::fs::write(data.join("keep.dat"), b"keep").unwrap();
        std::fs::write(data.join("stray.dat"), b"stray").unwrap();
        std::fs::write(data.join("il2cpp_data").join("stray2.dat"), b"stray").unwrap();
        // A file outside the data subdirectory must never be touched.
        std::fs::write(root.join("mxdclassic").join("Maplestory_Classic.exe"), b"exe").unwrap();

        let entries = vec![FileEntry {
            raw_path: "mxdclassic\\Maplestory_Classic_Data\\keep.dat".to_string(),
            file_location: "mxdclassic/Maplestory_Classic_Data/".to_string(),
            file_name: "keep.dat".to_string(),
            file_size: 4,
            md5_checksum: "0".to_string(),
        }];

        purge_data_files_in(&root, "mxdclassic", "Maplestory_Classic_Data", &entries).unwrap();

        assert!(data.join("keep.dat").exists());
        assert!(!data.join("stray.dat").exists());
        assert!(!data.join("il2cpp_data").exists()); // emptied directory removed
        assert!(root.join("mxdclassic").join("Maplestory_Classic.exe").exists());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn parses_header_location() {
        let (domain, base_path) = parse_header_location(
            "https://mxdver0.jijiagames.com/v3client/build/5/8848/apppc/1020|5|0.0.0.15",
        )
        .unwrap();
        assert_eq!(domain, "https://mxdver0.jijiagames.com");
        assert_eq!(base_path, "/v3client/build/5/8848/apppc/1020");
    }

    #[test]
    fn computes_obfuscated_file_name() {
        // UTF-16LE MD5 of "5_0.0.0.9_mxd\bdvid64.dll", uppercased.
        let name = obfuscated_file_name("0.0.0.9", "mxd\\bdvid64.dll");
        assert_eq!(name, "3A3BFEC833C1EA8EA541F20593ABFB0A");
    }

    #[test]
    fn splits_ranges_to_cover_whole_file() {
        let ranges = compute_ranges(1003, 5);
        assert_eq!(ranges.len(), 5);
        assert_eq!(ranges.first().unwrap().0, 0);
        assert_eq!(ranges.last().unwrap().1, 1002);
        // Contiguous, non-overlapping, and fully covering.
        for pair in ranges.windows(2) {
            assert_eq!(pair[1].0, pair[0].1 + 1);
        }
        let covered: u64 = ranges.iter().map(|(s, e)| e - s + 1).sum();
        assert_eq!(covered, 1003);
    }

    #[test]
    fn picks_segment_count_by_size() {
        assert_eq!(effective_segments(15, 5), 1); // tiny file -> single thread
        assert_eq!(effective_segments(MIN_SEGMENT_SIZE * 3, 5), 3);
        assert_eq!(effective_segments(MIN_SEGMENT_SIZE * 100, 5), 5); // capped
        assert_eq!(effective_segments(0, 5), 1);
    }

    #[test]
    fn builds_client_file_list_path_for_number() {
        assert_eq!(
            client_file_list_path(1020),
            "/v3client/build/5/8848/apppc/1020/client_all_files_list.dat"
        );
    }

    #[test]
    fn parses_build_selection() {
        assert_eq!("default".parse::<BuildSelection>(), Ok(BuildSelection::Default));
        assert_eq!("DEFAULT".parse::<BuildSelection>(), Ok(BuildSelection::Default));
        assert_eq!("1210".parse::<BuildSelection>(), Ok(BuildSelection::Specific(1210)));
        assert!("".parse::<BuildSelection>().is_err());
        assert!("latest".parse::<BuildSelection>().is_err());
    }

    #[test]
    fn parses_client_number_from_header() {
        let contents = "https://mxdver0.jijiagames.com/v3client/build/5/8848/apppc/961|5|0.0.0.9\n\
                        mxd\\bdvid64.dll|8432048|02D3A68F0F7EE2DEFEE6C315DC2F873E\n";
        assert_eq!(parse_client_number_from_header(contents), Some(961));
        assert_eq!(parse_client_number_from_header(""), None);
        let with_token = "https://mxdcclient.jijiagames.com/v3client/build/791001093/8859/apppc/1308/4363a694abeed0e406550ccd9eed3d85|791001093|0.0.0.55\nfile|1|AB\n";
        assert_eq!(parse_client_number_from_header(with_token), Some(1308));
    }

    /// Create a scratch client directory for manifest-generation tests.
    fn manifest_test_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "cmsdl_generate_manifest_{name}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn generates_manifest_from_local_client() {
        let root = manifest_test_root("cms");
        let mxd = root.join("mxd");
        std::fs::create_dir_all(mxd.join("Data").join("Base")).unwrap();
        std::fs::create_dir_all(mxd.join("DataBk")).unwrap();
        std::fs::write(
            mxd.join("LocalVersion3.xml"),
            r#"<?xmlversion="1.0"encoding="utf-8"?><Root><zone5_8848_v3>{"product_name":"zone5_8848_v3","version":{"v":"0.0.0.38","view":"V229.6"}}</zone5_8848_v3></Root>"#,
        )
        .unwrap();
        std::fs::write(mxd.join("MapleStory.exe"), b"abc").unwrap();
        std::fs::write(mxd.join("Data").join("Base").join("Base.wz"), b"hello").unwrap();
        // Patcher artifacts that must not appear in the manifest.
        std::fs::write(mxd.join("DataBk").join("old.wz"), b"old").unwrap();
        std::fs::write(mxd.join("Data").join(".incomplete"), b"x").unwrap();

        let out = root.join("out").join("client_all_files_list.dat");
        generate_manifest_with(&root, 1210, &out, &CMS_CONFIG).unwrap();
        let contents = std::fs::read_to_string(&out).unwrap();
        let lines: Vec<&str> = contents.lines().collect();

        assert_eq!(
            lines[0],
            "https://mxdver0.jijiagames.com/v3client/build/5/8848/apppc/1210|5|0.0.0.38"
        );
        assert!(lines.contains(&"mxd\\MapleStory.exe|3|900150983CD24FB0D6963F7D28E17F72"));
        assert!(lines.contains(
            &"mxd\\Data\\Base\\Base.wz|5|5D41402ABC4B2A76B9719D911017C592"
        ));
        assert!(!contents.contains("DataBk"));
        assert!(!contents.contains(".incomplete"));

        // The result must be consumable as a normal client file list.
        assert_eq!(parse_client_number_from_header(&contents), Some(1210));
        let (info, entries) = parse_client_file_list_with_paths(&contents).unwrap();
        assert_eq!(info.version, "0.0.0.38");
        assert_eq!(info.file_count, 3);
        assert!(entries
            .iter()
            .any(|(path, size)| path == "mxd/Data/Base/Base.wz" && *size == 5));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn skips_the_output_file_when_inside_the_client_tree() {
        let root = manifest_test_root("self");
        let mxd = root.join("mxd");
        std::fs::create_dir_all(&mxd).unwrap();
        std::fs::write(
            mxd.join("LocalVersion3.xml"),
            r#"<Root><zone5_8848_v3>{"version":{"v":"0.0.0.38"}}</zone5_8848_v3></Root>"#,
        )
        .unwrap();
        let out = mxd.join("generated.dat");
        std::fs::write(&out, b"stale manifest").unwrap();

        generate_manifest_with(&root, 1210, &out, &CMS_CONFIG).unwrap();
        let contents = std::fs::read_to_string(&out).unwrap();

        assert!(!contents.contains("generated.dat"));
        assert!(contents.contains("mxd\\LocalVersion3.xml|"));
    }

    #[test]
    fn generate_manifest_requires_local_version() {
        let root = manifest_test_root("no_version");
        std::fs::create_dir_all(root.join("mxd")).unwrap();
        std::fs::write(root.join("mxd").join("MapleStory.exe"), b"abc").unwrap();

        let err = generate_manifest_with(
            &root,
            1210,
            &root.join("out.dat"),
            &CMS_CONFIG,
        )
        .unwrap_err();

        assert!(err.to_string().contains("LocalVersion3.xml"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn writes_one_manifest_per_build_directory() {
        let root = manifest_test_root("range");
        let manifests = vec![
            (900u32, "first".to_string()),
            (920u32, "second".to_string()),
        ];

        write_manifests(&root, &manifests).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("900").join(CLIENT_FILE_LIST_FILE_NAME)).unwrap(),
            "first"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("920").join(CLIENT_FILE_LIST_FILE_NAME)).unwrap(),
            "second"
        );

        // An existing manifest is overwritten.
        write_manifests(&root, &[(900, "replaced".to_string())]).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("900").join(CLIENT_FILE_LIST_FILE_NAME)).unwrap(),
            "replaced"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn parses_last_client_version_ini() {
        assert_eq!(
            parse_last_client_version("[CMS]\nlast_client_version = 1023\n", "CMS"),
            Some(1023)
        );
        // Case-insensitive key within the section.
        assert_eq!(
            parse_last_client_version("[CMS]\nLAST_CLIENT_VERSION=1042", "CMS"),
            Some(1042)
        );
        // Ignores keys in other sections.
        assert_eq!(
            parse_last_client_version("[CMS]\nlast_client_version = 1023\n[CMS_CW]\nlast_client_version = 5\n", "CMS_CW"),
            Some(5)
        );
        // Comments and unrelated keys are ignored.
        assert_eq!(
            parse_last_client_version("; a comment\nother = 7\n", "CMS"),
            None
        );
        assert_eq!(parse_last_client_version("", "CMS"), None);
    }
}
