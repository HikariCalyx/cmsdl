use std::path::{Path, PathBuf};

use clap::{ArgGroup, Parser, ValueEnum};

/// cmsdl - a CLI downloader for the Greater China region mushroom game.
#[derive(Parser, Debug)]
#[command(name = "cmsdl", version, about, long_about = None)]
#[command(group(
    ArgGroup::new("action")
        .required(true)
        .args(["check", "download", "get_bit_torrent", "patch", "patch_file", "create_shortcut", "create_patch", "maintenance", "clear_nxoverlay", "upgrade_path_check"]),
))]
pub struct Cli {
    /// The region to operate on (case-insensitive).
    #[arg(value_enum, ignore_case = true)]
    pub region: Region,

    /// Check for available updates from the region.
    #[arg(long)]
    pub check: bool,

    /// Download the client from the region into the given directory.
    ///
    /// With `manual` region this is a URL to download (must be under
    /// mxdver0.jijiagames.com or mxdcclient.jijiagames.com).
    #[arg(long, value_name = "PATH|URL")]
    pub download: Option<String>,

    /// Download only the BitTorrent (.torrent) file for the latest version.
    #[arg(long)]
    pub get_bit_torrent: bool,

    /// Destination for --get-bit-torrent (a file path or an existing directory).
    /// Defaults to the torrent's own name in the current directory.
    #[arg(long, short = 'o', value_name = "PATH")]
    pub output: Option<PathBuf>,

    /// Operate on incremental patches for the region.
    ///
    /// Pass `list` to print every published patch. Pass a target version
    /// (e.g. `0.0.0.15`) or `latest` to apply patches up to that version to the
    /// client directory given as the second positional argument.
    ///
    /// For TMS, `latest` is resolved against both the production and the QA
    /// manifest, so a pre-release build is used when it is published there.
    #[arg(long, value_name = "VERSION|list")]
    pub patch: Option<String>,

    /// Client directory to download or patch (used with `--download`, or `--patch <version>`).
    #[arg(value_name = "CLIENT_DIR")]
    pub patch_target: Option<PathBuf>,

    /// Check whether the incremental patches needed to reach a target version
    /// are smaller than downloading the target version's full client.
    ///
    /// Supported for `cms`, `cms_cw`, `tms`, and `tms_qa`. Pass a target version
    /// (`0.0.0.22`-style for CMS, an integer like `285` for TMS/TMS QA) or `latest`,
    /// followed by the client directory.
    ///
    /// For TMS, `latest` is resolved against both the production and the QA
    /// manifest, and the full client is compared against the manifest that
    /// published the target version.
    ///
    /// Exit codes: 0 = patch is same size or smaller, 1 = no applicable patch,
    /// 2 = patches are larger than the full client, 3 = current client version
    /// cannot be read, 4 = target version is older than the current client,
    /// 100 = patch server cannot be accessed.
    #[arg(long, value_name = "VERSION|latest")]
    pub upgrade_path_check: Option<String>,

    /// Launch game after patching finishes.
    #[arg(long)]
    pub launch_after_patching: bool,

    /// Close the graphical window automatically once the operation finishes.
    ///
    /// Applies to the GUI patcher (`cms --patch <version> <dir>`) and the GUI
    /// downloader (`cms --download <dir>` / `tms[_qa] --download <dir>`); ignored
    /// when `--no-gui` is set. On a patch launch failure or a download failure
    /// the window stays open so the error remains visible.
    #[arg(long, alias = "close-after-patching", alias = "close-after-downloading")]
    pub close_after_finishing: bool,

    /// Do not show the graphical window; use console output only.
    ///
    /// With `cms --patch <version> <dir>`: patch in the console instead of the
    /// GUI. With `cms --download <dir>` / `tms[_qa] --download <dir>`: download in
    /// the console instead of the GUI. With `cms --create-shortcut`: the created
    /// shortcut launches the patcher in console mode (the `--no-gui` flag is
    /// embedded in it). On non-Windows platforms the GUI is never shown
    /// regardless of this flag.
    #[arg(long = "no-gui", alias = "no_gui")]
    pub no_gui: bool,

    /// Only download WZ files
    #[arg(long)]
    pub download_wz_only: bool,

    /// Delete files in the Data directory that are not listed in the manifest.
    ///
    /// With `--download`: runs after fetching the manifest and before downloading,
    /// removing any local files under `mxd/Data` (CMS),
    /// `mxdclassic/Maplestory_Classic_Data` (CMS CW), or `Data` (TMS/TMS QA) that
    /// are absent from the manifest.
    ///
    /// With `--patch latest`: runs after patching completes, removing stray files
    /// under `mxd/Data` (CMS) or `mxdclassic/Maplestory_Classic_Data` (CMS CW)
    /// that are not in the latest full client manifest.
    #[arg(long)]
    pub purge_wz_files: bool,

    /// Preserve original WZ files during patching by renaming mxd/Data to
    /// mxd/DataBk before applying patches that touch files under mxd/Data.
    ///
    /// When a patch manifest contains delta or new entries under mxd/Data, the
    /// directory is backed up and patched files are written to a fresh mxd/Data.
    /// Files outside mxd/Data are overwritten normally. If patching is interrupted
    /// the presence of mxd/Data/.incomplete triggers the same behaviour on resume,
    /// so this flag only needs to be passed once.
    #[arg(long, alias = "keep-old-wz")]
    pub keep_old_wz_files: bool,

    /// Launch the game through rslocalehook when present.
    ///
    /// With `--create-shortcut`: if the rslocalehook directory with all
    /// required files exists under the target directory, the created shortcut
    /// will include `--lrhook` so subsequent launches also use rslocalehook.
    ///
    /// With `--patch --launch-after-patching`: if the rslocalehook directory
    /// is present, the game is launched through `rslocalehook.exe run` with the
    /// pre-configured Simplified Chinese locale; otherwise a warning is printed
    /// and the game launches directly.
    #[arg(long)]
    pub lrhook: bool,

    /// Apply a local `.patch` file directly to the client directory (TMS/TMS QA only).
    ///
    /// Pass the path to a `.patch` file; the client directory is given as
    /// the positional argument.  No version detection or download is performed.
    #[arg(long, value_name = "PATH")]
    pub patch_file: Option<PathBuf>,

    /// Create a launcher shortcut for the CMS client at the given directory.
    /// (Windows only.)
    #[arg(long, value_name = "PATH")]
    pub create_shortcut: Option<PathBuf>,

    /// Create a KMST1125-format binary patch from two client directories.
    ///
    /// The generated patch file can be applied with WzComparerR2.
    #[arg(long)]
    pub create_patch: bool,

    /// Fetch and display the most recent maintenance notice for CMS.
    #[arg(long)]
    pub maintenance: bool,

    /// Clear every NxOverlay cache directory under
    /// `%LocalAppData%\Nexon\` (Windows only).  Only valid with the
    /// `manual` region, e.g. `cmsdl manual --clear-nxoverlay`.
    #[arg(long)]
    pub clear_nxoverlay: bool,

    /// Use a specific maintenance notice ID (with `--download` or
    /// `--maintenance`).  Bypasses the normal latest-maintenance search.
    #[arg(long, value_name = "ID")]
    pub maintid: Option<u64>,

    /// Path to the *old* client directory (used with `--create-patch`).
    #[arg(long, value_name = "PATH")]
    pub old: Option<PathBuf>,

    /// Path to the *new* client directory (used with `--create-patch`).
    #[arg(long, value_name = "PATH")]
    pub new: Option<PathBuf>,

    /// Only validate and print information; do not download anything.
    ///
    /// Only valid with `manual --download`.  Combine with `--verbose` to see
    /// response headers and the resolved signed URL.
    #[arg(long)]
    pub dry_run: bool,

    /// Output the result as JSON (suppresses informational messages).
    ///
    /// With `--check`: prints a single JSON object with `region`, `build`,
    /// `version`, `files`, and `total_size` fields, or `{}` on failure.
    ///
    /// With `--patch list`: prints a JSON array of objects with `from`, `to`,
    /// `version_view`, and `size` (bytes) fields, or `[]` on failure.
    ///
    /// With `--maintenance`: prints a JSON object with `id`, `title`,
    /// `publish_date`, and `body` fields.  The body is markdown-formatted
    /// plain text.  Combine with `--discord` to include ANSI color codes in
    /// the body (for Discord `ansi` code blocks).
    #[arg(long)]
    pub json: bool,

    /// Include ANSI color codes in the `--json` body (only meaningful with
    /// `--maintenance --json`).  The resulting body is suitable for use inside
    /// a Discord ```ansi … ``` code block.
    #[arg(long)]
    pub discord: bool,

    /// Enable verbose output.
    ///
    /// With `--check`, also lists the files that would be downloaded (filtered
    /// when `--filter` or `--filter-regex` is supplied).
    #[arg(short, long, action = clap::ArgAction::Count, global = true)]
    pub verbose: u8,

    /// Keep only files whose path contains one of the given substrings.
    ///
    /// Pass a colon-separated list of conditions, e.g.
    /// `--filter="Base:Character:Etc"`. Backslashes are treated as forward
    /// slashes when matching. Cannot be combined with `--filter-regex`.
    #[arg(long, value_name = "COND1[:COND2...]", require_equals = true)]
    pub filter: Option<String>,

    /// Keep only files whose path matches one of the given regex patterns.
    ///
    /// Pass a colon-separated list of patterns, e.g.
    /// `--filter-regex="^mxd/Base":".wz$"`. Cannot be combined with `--filter`.
    #[arg(long, value_name = "PAT1[:PAT2...]", require_equals = true)]
    pub filter_regex: Option<String>,

    /// Invert the filter: keep only files that do NOT match.
    ///
    /// Can be used together with `--filter` or `--filter-regex`.
    #[arg(long)]
    pub invert_filter: bool,

    /// Use a specific build number or the launcher's default build.
    ///
    /// Only valid with `--download` and `--check` for the `cms` (or `cms_cw`)
    /// region. Pass `default` to download the build advertised by the
    /// launcher's initial file list, or a numeric build to fetch that manifest
    /// directly; an error is returned if the build does not exist on the
    /// server.
    #[arg(long, value_name = "NUMBER|default")]
    pub build: Option<crate::cms::BuildSelection>,

    /// With `--patch list`, show only patches whose major version is at least
    /// this number (e.g. `--build-since=225` shows V225.x and later).
    #[arg(long, value_name = "NUMBER")]
    pub build_since: Option<u32>,

    /// Skip TLS certificate verification for all downloads (INSECURE).
    ///
    /// Use only when a download fails because the server's certificate cannot
    /// be verified and you trust the network. This disables protection against
    /// man-in-the-middle attacks.
    #[arg(long, global = true)]
    pub allow_insecure: bool,

    /// Route all traffic through a proxy.
    ///
    /// Pass a URL to use a specific proxy, e.g. `--proxy=socks5://127.0.0.1:6000`
    /// or `--proxy=http://127.0.0.1:8080`. Pass the flag with no value
    /// (`--proxy`) to use the system proxy (taken from the `*_PROXY` environment
    /// variables, or the Windows Internet Settings on Windows).
    #[arg(long, global = true, value_name = "URL", num_args = 0..=1, require_equals = true)]
    pub proxy: Option<Option<String>>,
}

/// Supported game regions.
#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    /// Mainland region, officially known as 冒险岛Online in Chinese.
    Cms,
    /// Mainland region (alternative), behaves identically to Cms for now.
    #[value(name = "cms_cw")]
    CmsCw,
    /// Taiwan and SARs region, officially known as 新楓之谷 in Chinese.
    Tms,
    /// TMS QA environment, using its alternate product manifest.
    #[value(name = "tms_qa")]
    TmsQa,
    /// Manual single-file download from a signed CMS CDN URL.
    Manual,
}

impl std::fmt::Display for Region {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let code = match self {
            Region::Cms => "CMS",
            Region::CmsCw => "CMS_CW",
            Region::Tms => "TMS",
            Region::TmsQa => "TMS_QA",
            Region::Manual => "manual",
        };
        f.write_str(code)
    }
}

impl Region {
    /// Lowercase region token as accepted on the command line
    /// (e.g. `cms`, `cms_cw`, `tms`, `tms_qa`, `manual`).
    pub fn code(self) -> &'static str {
        match self {
            Region::Cms => "cms",
            Region::CmsCw => "cms_cw",
            Region::Tms => "tms",
            Region::TmsQa => "tms_qa",
            Region::Manual => "manual",
        }
    }

    pub fn is_tms(self) -> bool {
        matches!(self, Region::Tms | Region::TmsQa)
    }

    pub fn is_tms_qa(self) -> bool {
        self == Region::TmsQa
    }
}

/// The patch sub-action selected by `--patch`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatchAction {
    /// List every published incremental patch.
    List,
    /// Apply patches up to `version` (or the latest) into `target`.
    Apply { version: String, target: PathBuf },
}

/// The resolved action to perform, derived from the CLI flags.
#[derive(Debug)]
pub enum Action {
    Check,
    Download(PathBuf),
    /// Manual single-file download: URL, target directory, custom output filename.
    ManualDownload {
        url: String,
        target_dir: PathBuf,
        output: Option<PathBuf>,
    },
    GetBitTorrent(Option<PathBuf>),
    Patch(PatchAction),
    CreateShortcut(PathBuf),
    CreatePatch {
        old_dir: PathBuf,
        new_dir: PathBuf,
        out_file: PathBuf,
    },
    /// Fetch and display the most recent maintenance notice.
    Maintenance { maint_id: Option<u64> },
    /// Clear the NxOverlay cache directories (Windows only).
    ClearNxOverlay,
    /// Apply a local `.patch` file directly (TMS format).
    PatchFile { patch_path: PathBuf, target_dir: PathBuf },
    /// Compare the total size of the incremental patch chain to a target
    /// version against the full client for that version (CMS / CMS_CW only).
    UpgradePathCheck { version: String, target: PathBuf },
}

impl Cli {
    /// Resolve the mutually exclusive action flags into a single [`Action`].
    ///
    /// The arg group guarantees exactly one of the flags is set.
    pub fn action(&self) -> anyhow::Result<Action> {
        if self.purge_wz_files && self.download.is_none() && self.patch.is_none() {
            anyhow::bail!(
                "--purge-wz-files requires --download or --patch"
            );
        }

        let action = if self.check {
            Action::Check
        } else if let Some(arg) = &self.download {
            if self.region == Region::Manual {
                let target_dir = self.patch_target.clone().ok_or_else(|| {
                    anyhow::anyhow!(
                        "manual download requires a target directory, e.g. \
                         `cmsdl manual --download <url> /path/to/target`"
                    )
                })?;
                Action::ManualDownload {
                    url: arg.clone(),
                    target_dir: sanitize_path(&target_dir),
                    output: self.output.as_deref().map(sanitize_path),
                }
            } else {
                Action::Download(sanitize_path(Path::new(arg)))
            }
        } else if self.get_bit_torrent {
            Action::GetBitTorrent(self.output.as_deref().map(sanitize_path))
        } else if let Some(path) = &self.create_shortcut {
            if self.region.is_tms() {
                anyhow::bail!(
                    "--create-shortcut is not supported for region '{}'; \
                     shortcut creation is only available for 'cms' (or 'cms_cw')",
                    self.region.code()
                );
            }
            Action::CreateShortcut(sanitize_path(path))
        } else if let Some(version) = &self.upgrade_path_check {
            if !matches!(
                self.region,
                Region::Cms | Region::CmsCw | Region::Tms | Region::TmsQa
            ) {
                anyhow::bail!(
                    "--upgrade-path-check is only supported for region 'cms', 'cms_cw', 'tms', or 'tms_qa'"
                );
            }
            let target = self.patch_target.as_deref().ok_or_else(|| {
                anyhow::anyhow!(
                    "--upgrade-path-check requires a client directory, e.g. \
                     `cmsdl cms --upgrade-path-check {version} /path/to/client`"
                )
            })?;
            Action::UpgradePathCheck {
                version: version.clone(),
                target: sanitize_path(target),
            }
        } else if let Some(patch) = &self.patch {
            if patch.eq_ignore_ascii_case("list") {
                Action::Patch(PatchAction::List)
            } else {
                let target = self.patch_target.as_deref().ok_or_else(|| {
                    anyhow::anyhow!(
                        "applying patches requires a client directory, e.g. \
                         `cmsdl cms --patch {patch} /path/to/client`"
                    )
                })?;
                Action::Patch(PatchAction::Apply {
                    version: patch.clone(),
                    target: sanitize_path(target),
                })
            }
        } else if self.create_patch {
            if self.region != Region::Manual {
                anyhow::bail!(
                    "--create-patch is only supported for region 'manual'; \
                     use `cmsdl manual --create-patch ...`"
                );
            }
            let old_dir = self.old.as_deref().ok_or_else(|| {
                anyhow::anyhow!("--create-patch requires --old <PATH>")
            })?;
            let new_dir = self.new.as_deref().ok_or_else(|| {
                anyhow::anyhow!("--create-patch requires --new <PATH>")
            })?;
            let out_file = self.output.as_deref().ok_or_else(|| {
                anyhow::anyhow!("--create-patch requires --output <PATH>")
            })?;
            Action::CreatePatch {
                old_dir: sanitize_path(old_dir),
                new_dir: sanitize_path(new_dir),
                out_file: sanitize_path(out_file),
            }
        } else if self.clear_nxoverlay {
            if self.region != Region::Manual {
                anyhow::bail!(
                    "--clear-nxoverlay is only supported for region 'manual'; \
                     use `cmsdl manual --clear-nxoverlay`"
                );
            }
            Action::ClearNxOverlay
        } else if self.maintenance {
            if self.region == Region::Manual {
                anyhow::bail!(
                    "--maintenance is not supported for region 'manual'; \
                     use `cmsdl cms --maintenance`, `cmsdl cms_cw --maintenance`, or `cmsdl tms[_qa] --maintenance`"
                );
            }
            Action::Maintenance {
                maint_id: self.maintid,
            }
        } else if let Some(patch_path) = &self.patch_file {
            let target_dir = self.patch_target.clone().ok_or_else(|| {
                anyhow::anyhow!(
                    "--patch-file requires a client directory, e.g. \
                     `cmsdl tms[_qa] --patch-file /path/to/file.patch /path/to/client`"
                )
            })?;
            Action::PatchFile {
                patch_path: sanitize_path(patch_path),
                target_dir: sanitize_path(&target_dir),
            }
        } else {
            unreachable!("clap ArgGroup guarantees exactly one action is set")
        };
        Ok(action)
    }
}

/// Strip surrounding quote characters from a path argument.
///
/// On Windows, a quoted path ending in a backslash (e.g. `"D:\My Games\"`)
/// has its closing quote escaped by the shell, so the program receives a
/// literal trailing `"` (e.g. `D:\My Games\"`). A leading `"` can survive in
/// similar situations. Both are illegal in Windows paths and break directory
/// creation, so we trim any matching/stray surrounding quotes here.
fn sanitize_path(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    let trimmed = s.trim().trim_matches(|c| c == '"' || c == '\'');

    // On Windows, `"D:\"` is parsed by the shell as the escaped sequence
    // `D:"` (the backslash escapes the closing quote and is consumed), which
    // trims down to a bare drive specifier `D:`. That is a *drive-relative*
    // path (current dir on D:), not the root. Restore the separator so it
    // resolves to the drive root `D:\` as the user intended.
    if is_bare_drive_spec(trimmed) {
        return PathBuf::from(format!("{trimmed}\\"));
    }

    PathBuf::from(trimmed)
}

/// Return `true` if `s` is a bare Windows drive specifier like `C:` or `d:`
/// (a drive letter followed by a colon and nothing else).
fn is_bare_drive_spec(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

#[cfg(test)]
mod tests {
    use super::{Cli, Region};
    use clap::Parser;

    #[test]
    fn parses_tms_qa_region() {
        let cli = Cli::try_parse_from(["cmsdl", "tms_qa", "--check"]).unwrap();
        assert_eq!(cli.region, Region::TmsQa);
    }
}
