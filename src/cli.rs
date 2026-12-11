use std::path::{Path, PathBuf};

use clap::{ArgGroup, Parser, ValueEnum};

/// cmsdl - a CLI downloader for the Greater China region mushroom game.
#[derive(Parser, Debug)]
#[command(name = "cmsdl", version, about, long_about = None)]
#[command(group(
    ArgGroup::new("action")
        .required(true)
        .args(["check", "download", "get_bit_torrent", "save_manifest", "generate_manifest", "patch", "patch_file", "create_shortcut", "create_patch", "maintenance", "clear_nxoverlay", "upgrade_path_check", "check_wz_version", "sniffer"]),
))]
pub struct Cli {
    /// The region to operate on (case-insensitive).
    #[arg(value_enum, ignore_case = true)]
    pub region: Region,

    /// Check for available updates from the region.
    ///
    /// With `--use-backup`, checks the mirrored manifests instead and reports
    /// the newest mirrored build (see `--use-backup`).
    ///
    /// Without `--use-backup`, if `--build` names a build that the origin
    /// server no longer serves (for example a hidden build), the check falls
    /// back to the backup mirrors automatically and marks the result
    /// `(backup)`.
    #[arg(long)]
    pub check: bool,

    /// Download the client from the region into the given directory.
    ///
    /// With `manual` region this is a URL to download (must be under
    /// mxdver0.jijiagames.com or mxdcclient.jijiagames.com).
    ///
    /// If the origin server cannot serve the requested build (`--build`) or
    /// its manifest cannot be fetched, the download falls back to the backup
    /// mirrors automatically (see `--use-backup`).
    #[arg(long, value_name = "PATH|URL")]
    pub download: Option<String>,

    /// Download only the BitTorrent (.torrent) file for the latest version.
    #[arg(long)]
    pub get_bit_torrent: bool,

    /// Destination for --get-bit-torrent or --generate-manifest (a file path or
    /// an existing directory). For --get-bit-torrent it defaults to the
    /// torrent's own name in the current directory; --generate-manifest
    /// requires it.
    #[arg(long, short = 'o', value_name = "PATH")]
    pub output: Option<PathBuf>,

    /// Save the region's manifest file to the given path.
    ///
    /// For `cms` and `cms_cw` this saves `client_all_files_list.dat`; use
    /// `--build` to select a build (the latest build is used otherwise). For
    /// `tms` and `tms_qa` this saves `productInfo.json`. When the path is an
    /// existing directory the file is written inside it under its own name.
    /// Any existing destination file is overwritten.
    ///
    /// With `--build-since <NUMBER>` (cms/cms_cw only) the path is treated as a
    /// directory root and one manifest is saved per available build as
    /// `<PATH>/<build>/client_all_files_list.dat`.
    #[arg(long, value_name = "PATH")]
    pub save_manifest: Option<PathBuf>,

    /// Regenerate the CMS client file list (`client_all_files_list.dat`) from a
    /// local client directory, writing the result to `--output`.
    ///
    /// Only supported for `cms` and `cms_cw`. The client directory is given as
    /// the positional argument. `--build <NUMBER>` is required because the
    /// build number only exists in the manifest header (it cannot be derived
    /// from the installed files). The version is read from the client's
    /// `LocalVersion3.xml`; files under the data directory are listed with
    /// their size and MD5. `DataBk` and `.incomplete` patcher artifacts are
    /// skipped.
    #[arg(long)]
    pub generate_manifest: bool,

    /// Query/download from the backup manifest mirrors instead of the region's
    /// official manifest endpoint.
    ///
    /// Manifests are mirrored in `HikariCalyx/cmsdl_manifest` on GitHub and
    /// Gitee. Contents are read from the GitHub raw files
    /// (`raw.githubusercontent.com/HikariCalyx/cmsdl_manifest/main/manifests/<region>/<build>/`),
    /// falling back to Gitee (`gitee.com/HikariCalyx/cmsdl_manifest/raw/main/...`);
    /// the available builds are the union of both repositories' API listings.
    /// Set `GITHUB_TOKEN`/`GH_TOKEN` and/or `GITEE_TOKEN` to raise the API rate
    /// limits.
    ///
    /// With `--download`: when `--build` is omitted or `default`, the newest
    /// mirrored build is downloaded. With `--check`: reports the newest
    /// mirrored build (or `--build <NUMBER>`), and `--build-since <NUMBER>`
    /// (cms/cms_cw) lists the mirrored builds from that number upward. Only the
    /// manifest comes from the mirrors; client files are downloaded from the
    /// URLs recorded in it.
    ///
    /// With `--patch` (cms/cms_cw): files that could not be patched are
    /// repaired from the mirrored manifest whose version matches the patch
    /// target. This is never used automatically: without the flag, patching
    /// only reads the origin server (as before).
    #[arg(long)]
    pub use_backup: bool,

    /// Operate on incremental patches for the region.
    ///
    /// Pass `list` to print every published patch. Pass a target version
    /// (e.g. `0.0.0.15`) or `latest` to apply patches up to that version to the
    /// client directory given as the second positional argument.
    ///
    /// For TMS, `latest` is resolved against both the production and the QA
    /// manifest, so a pre-release build is used when it is published there.
    ///
    /// Add `--use-backup` (cms/cms_cw) to repair patch failures from the
    /// mirrored manifest instead of the origin server.
    #[arg(long, value_name = "VERSION|list")]
    pub patch: Option<String>,

    /// Client directory to download, patch, or generate a manifest from
    /// (used with `--download`, `--patch <version>`, or `--generate-manifest`).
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

    /// Print the WZ version stored in a client's `Base.wz` and exit.
    ///
    /// Undocumented: used by the Windows installer's manual-patch flow.  The
    /// path may be the client directory (containing `Data/Base/Base.wz`), a
    /// directory that directly contains `Base.wz`, or the `Base.wz` file
    /// itself.  Only the version number is written to stdout, so callers can
    /// capture it directly.  Only valid with the `manual` region.
    #[arg(long, value_name = "PATH", hide = true)]
    pub check_wz_version: Option<PathBuf>,

    /// Check whether a single file exists on the CMS download server and
    /// print its size and last-modified date.
    ///
    /// Requires `--file`, a numeric `--build`, and `--localversion`, e.g.
    /// `cmsdl cms --sniffer --file mxd/Data/Base/Base.wz --build 1256
    /// --localversion 0.0.0.39`. Only valid for `cms` and `cms_cw`.
    #[arg(long)]
    pub sniffer: bool,

    /// File path (relative to the client root) to look up with `--sniffer`.
    #[arg(long, value_name = "PATH")]
    pub file: Option<String>,

    /// With `--sniffer`, probe every build in an inclusive range (e.g.
    /// `--build-range 1257-1300`) and list the builds where the file exists.
    /// Replaces `--build`.
    #[arg(long, value_name = "START-END")]
    pub build_range: Option<BuildRange>,
    /// Client version string used to locate the file with `--sniffer`
    /// (e.g. `0.0.0.39`).
    #[arg(long, value_name = "VERSION")]
    pub localversion: Option<String>,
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

    /// Output the result as JSON (suppresses informational messages and
    /// warnings).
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

    /// Print one progress line per file while patching or repairing.
    ///
    /// Used by the Windows installer: it runs the patcher through
    /// `nsExec::ExecToLog`, so these lines appear in the installer's details
    /// pane instead of an invisible console progress bar.
    #[arg(long, global = true)]
    pub nsis: bool,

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
    /// Only valid with `--download`, `--check`, and `--save-manifest` for the
    /// `cms` (or `cms_cw`) region, and with `--use-backup` for any region. Pass
    /// `default` to download the build advertised by the launcher's initial
    /// file list, or a numeric build to fetch that manifest directly; an error
    /// is returned if the build does not exist on the server. With
    /// `--use-backup`, `default` (or omitting `--build`) means the newest
    /// mirrored build.
    ///
    /// Required with `--generate-manifest`, and must be numeric (e.g.
    /// `--build 1210`), because the build number is only recorded in the
    /// manifest header.
    #[arg(long, value_name = "NUMBER|default")]
    pub build: Option<crate::cms::BuildSelection>,

    /// With `--check` (cms/cms_cw), list the builds from this number to the
    /// latest, querying the origin server and the backup mirrors at the same
    /// time; builds that only exist on the mirrors are marked `(backup)` in
    /// the LAST-MODIFIED column. With `--check --use-backup`, list the
    /// mirrored builds from this number upward instead.
    ///
    /// With `--save-manifest` (cms/cms_cw), save one manifest per available
    /// build from this number upward into `<PATH>/<build>/`, e.g.
    /// `<PATH>/900/client_all_files_list.dat`,
    /// `<PATH>/920/client_all_files_list.dat`. Cannot be combined with
    /// `--build` in this mode.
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

/// An inclusive build-number range parsed from `START-END`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildRange {
    pub start: u32,
    pub end: u32,
}

impl std::str::FromStr for BuildRange {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let bad = || format!("invalid build range '{value}': expected START-END, e.g. 1257-1300");
        let (a, b) = value.trim().split_once('-').ok_or_else(bad)?;
        let start: u32 = a.trim().parse().map_err(|_| bad())?;
        let end: u32 = b.trim().parse().map_err(|_| bad())?;
        if start > end {
            return Err(format!("invalid build range '{value}': start is greater than end"));
        }
        Ok(BuildRange { start, end })
    }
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
    /// Save the region's manifest file to the given path.
    SaveManifest {
        path: PathBuf,
        /// When set, save one manifest per available build under
        /// `<path>/<build>/` starting at this build.
        build_since: Option<u32>,
    },
    /// Regenerate a `client_all_files_list.dat` from a local client directory
    /// for the given CMS build.
    GenerateManifest {
        client_dir: PathBuf,
        output: PathBuf,
        build: u32,
    },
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
    /// Print the WZ version of a client's `Base.wz` (undocumented helper).
    CheckWzVersion { path: PathBuf },
    /// Probe a single file on the CDN for existence, size and mtime.
    Sniffer { file: String, build: u32, build_end: Option<u32>, version: String },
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
        // Undocumented helper for the installer's manual-patch flow.
        if let Some(path) = &self.check_wz_version {
            if self.region != Region::Manual {
                anyhow::bail!(
                    "--check-wz-version is only supported for region 'manual'; \
                     use `cmsdl manual --check-wz-version <PATH>`"
                );
            }
            return Ok(Action::CheckWzVersion {
                path: sanitize_path(path),
            });
        }

        if self.sniffer {
            if !matches!(self.region, Region::Cms | Region::CmsCw) {
                anyhow::bail!("--sniffer is only supported for region 'cms' (or 'cms_cw')");
            }
            let file = self
                .file
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| anyhow::anyhow!("--sniffer requires --file <PATH>"))?;
            let version = self
                .localversion
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| anyhow::anyhow!("--sniffer requires --localversion <VERSION>"))?;
            let (build, build_end) = match (self.build, self.build_range) {
                (Some(_), Some(_)) => {
                    anyhow::bail!("--build and --build-range cannot be used together")
                }
                (Some(crate::cms::BuildSelection::Specific(n)), None) => (n, None),
                (None, Some(r)) => (r.start, Some(r.end)),
                _ => anyhow::bail!(
                    "--sniffer requires a numeric --build <NUMBER> or --build-range <START-END>"
                ),
            };
            return Ok(Action::Sniffer {
                file: file.to_owned(),
                build,
                build_end,
                version: version.to_owned(),
            });
        }

        if self.purge_wz_files && self.download.is_none() && self.patch.is_none() {
            anyhow::bail!(
                "--purge-wz-files requires --download or --patch"
            );
        }

        if self.use_backup {
            if self
                .patch
                .as_deref()
                .map_or(false, |value| value.eq_ignore_ascii_case("list"))
            {
                anyhow::bail!("--use-backup is not supported with `--patch list`");
            }
            let patch_apply = self.patch.is_some();
            if self.download.is_none() && !self.check && !patch_apply {
                anyhow::bail!(
                    "--use-backup is only supported with --check, --download or --patch"
                );
            }
            if patch_apply && !matches!(self.region, Region::Cms | Region::CmsCw) {
                anyhow::bail!(
                    "--use-backup with --patch is only supported for region 'cms' \
                     (or 'cms_cw')"
                );
            }
            if self.region == Region::Manual {
                anyhow::bail!("--use-backup is not supported for region 'manual'");
            }
            if self.download.is_some() && self.build_since.is_some() {
                anyhow::bail!("--build-since cannot be combined with --download");
            }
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
        } else if let Some(path) = &self.save_manifest {
            if self.region == Region::Manual {
                anyhow::bail!(
                    "--save-manifest is not supported for region 'manual'; \
                     use `cmsdl cms[_cw] --save-manifest <PATH>` or \
                     `cmsdl tms[_qa] --save-manifest <PATH>`"
                );
            }
            if self.build_since.is_some() {
                if self.build.is_some() {
                    anyhow::bail!(
                        "--build and --build-since cannot be used together with --save-manifest"
                    );
                }
                if !matches!(self.region, Region::Cms | Region::CmsCw) {
                    anyhow::bail!(
                        "--build-since with --save-manifest is only supported for region \
                         'cms' (or 'cms_cw')"
                    );
                }
            }
            Action::SaveManifest {
                path: sanitize_path(path),
                build_since: self.build_since,
            }
        } else if self.generate_manifest {
            if !matches!(self.region, Region::Cms | Region::CmsCw) {
                anyhow::bail!(
                    "--generate-manifest is only supported for region 'cms' or 'cms_cw'"
                );
            }
            let client_dir = self.patch_target.clone().ok_or_else(|| {
                anyhow::anyhow!(
                    "--generate-manifest requires a client directory, e.g. \
                     `cmsdl cms --generate-manifest /path/to/client --build 1210 -o manifest.dat`"
                )
            })?;
            let output = self.output.clone().ok_or_else(|| {
                anyhow::anyhow!(
                    "--generate-manifest requires an output path, e.g. \
                     `cmsdl cms --generate-manifest /path/to/client --build 1210 -o manifest.dat`"
                )
            })?;
            let build = match self.build {
                Some(crate::cms::BuildSelection::Specific(number)) => number,
                Some(crate::cms::BuildSelection::Default) => {
                    anyhow::bail!(
                        "--generate-manifest requires a numeric --build (e.g. --build 1210); \
                         'default' needs the launcher's file list and cannot be resolved offline"
                    );
                }
                None => {
                    anyhow::bail!(
                        "--generate-manifest requires --build <NUMBER> \
                         (the build number only exists in the manifest header), \
                         e.g. --build 1210"
                    );
                }
            };
            Action::GenerateManifest {
                client_dir: sanitize_path(&client_dir),
                output: sanitize_path(&output),
                build,
            }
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
    use super::{Action, Cli, PatchAction, Region};
    use clap::Parser;
    use std::path::PathBuf;

    #[test]
    fn parses_tms_qa_region() {
        let cli = Cli::try_parse_from(["cmsdl", "tms_qa", "--check"]).unwrap();
        assert_eq!(cli.region, Region::TmsQa);
    }

    #[test]
    fn parses_save_manifest_action() {
        let cli = Cli::try_parse_from([
            "cmsdl",
            "cms",
            "--save-manifest",
            "out/client_all_files_list.dat",
            "--build",
            "1210",
        ])
        .unwrap();
        assert_eq!(
            cli.save_manifest,
            Some(PathBuf::from("out/client_all_files_list.dat"))
        );
        match cli.action().unwrap() {
            Action::SaveManifest { path, build_since } => {
                assert_eq!(path, PathBuf::from("out/client_all_files_list.dat"));
                assert_eq!(build_since, None);
            }
            other => panic!("unexpected action: {other:?}"),
        }
    }

    #[test]
    fn parses_save_manifest_since_action() {
        let cli = Cli::try_parse_from([
            "cmsdl",
            "cms",
            "--save-manifest",
            "manifests",
            "--build-since",
            "900",
        ])
        .unwrap();
        match cli.action().unwrap() {
            Action::SaveManifest { path, build_since } => {
                assert_eq!(path, PathBuf::from("manifests"));
                assert_eq!(build_since, Some(900));
            }
            other => panic!("unexpected action: {other:?}"),
        }
    }

    #[test]
    fn save_manifest_since_rejects_build_and_non_cms() {
        let with_build = Cli::try_parse_from([
            "cmsdl",
            "cms",
            "--save-manifest",
            "manifests",
            "--build-since",
            "900",
            "--build",
            "1210",
        ])
        .unwrap();
        assert!(with_build.action().is_err());

        let tms = Cli::try_parse_from([
            "cmsdl",
            "tms",
            "--save-manifest",
            "manifests",
            "--build-since",
            "900",
        ])
        .unwrap();
        assert!(tms.action().is_err());
    }

    #[test]
    fn rejects_save_manifest_for_manual() {
        let cli =
            Cli::try_parse_from(["cmsdl", "manual", "--save-manifest", "productInfo.json"])
                .unwrap();
        assert!(cli.action().is_err());
    }

    #[test]
    fn parses_check_wz_version_for_manual() {
        let cli =
            Cli::try_parse_from(["cmsdl", "manual", "--check-wz-version", "C:/game"]).unwrap();
        match cli.action().unwrap() {
            Action::CheckWzVersion { path } => assert_eq!(path, PathBuf::from("C:/game")),
            other => panic!("unexpected action: {other:?}"),
        }

        // The helper is only exposed through the `manual` region.
        let tms = Cli::try_parse_from(["cmsdl", "tms", "--check-wz-version", "C:/game"]).unwrap();
        assert!(tms.action().is_err());
    }

    /// The installer appends `--nsis` after its regular arguments.
    #[test]
    fn accepts_nsis_switch_after_the_action_arguments() {
        let cli = Cli::try_parse_from([
            "cmsdl", "tms", "--patch-file", "p.patch", "C:/game", "--nsis",
        ])
        .unwrap();
        assert!(cli.nsis);
        assert!(matches!(
            cli.action().unwrap(),
            Action::PatchFile { .. }
        ));
    }

    #[test]
    fn parses_generate_manifest_action() {
        let cli = Cli::try_parse_from([
            "cmsdl",
            "cms",
            "--generate-manifest",
            "/path/to/client",
            "--build",
            "1210",
            "-o",
            "manifest.dat",
        ])
        .unwrap();
        match cli.action().unwrap() {
            Action::GenerateManifest {
                client_dir,
                output,
                build,
            } => {
                assert_eq!(client_dir, PathBuf::from("/path/to/client"));
                assert_eq!(output, PathBuf::from("manifest.dat"));
                assert_eq!(build, 1210);
            }
            other => panic!("unexpected action: {other:?}"),
        }
    }

    #[test]
    fn generate_manifest_requires_a_numeric_build() {
        let no_build =
            Cli::try_parse_from(["cmsdl", "cms", "--generate-manifest", "/c", "-o", "m.dat"])
                .unwrap();
        assert!(no_build.action().is_err());

        let default_build = Cli::try_parse_from([
            "cmsdl",
            "cms",
            "--generate-manifest",
            "/c",
            "-o",
            "m.dat",
            "--build",
            "default",
        ])
        .unwrap();
        assert!(default_build.action().is_err());
    }

    #[test]
    fn generate_manifest_is_cms_only() {
        let cli = Cli::try_parse_from([
            "cmsdl",
            "tms",
            "--generate-manifest",
            "/c",
            "-o",
            "m.dat",
            "--build",
            "1210",
        ])
        .unwrap();
        assert!(cli.action().is_err());
    }

    #[test]
    fn generate_manifest_requires_client_dir_and_output() {
        let no_dir =
            Cli::try_parse_from(["cmsdl", "cms", "--generate-manifest", "--build", "1210"])
                .unwrap();
        assert!(no_dir.action().is_err());

        let no_output =
            Cli::try_parse_from(["cmsdl", "cms", "--generate-manifest", "/c", "--build", "1210"])
                .unwrap();
        assert!(no_output.action().is_err());
    }

    #[test]
    fn parses_backup_download_for_tms() {
        let cli = Cli::try_parse_from([
            "cmsdl", "tms", "--download", "/c", "--use-backup", "--build", "286",
        ])
        .unwrap();
        assert!(cli.use_backup);
        assert_eq!(cli.build, Some(crate::cms::BuildSelection::Specific(286)));
        match cli.action().unwrap() {
            Action::Download(path) => assert_eq!(path, PathBuf::from("/c")),
            other => panic!("unexpected action: {other:?}"),
        }
    }

    #[test]
    fn backup_download_without_build_uses_newest_mirrored() {
        // `--build` is optional with `--use-backup`: the newest mirrored build
        // is resolved at run time (via the GitHub API).
        for build in [None, Some("default")] {
            let mut args = vec!["cmsdl", "cms", "--download", "/c", "--use-backup"];
            if let Some(build) = build {
                args.extend(["--build", build]);
            }
            let cli = Cli::try_parse_from(args).unwrap();
            assert!(cli.use_backup);
            assert!(cli.action().is_ok());
        }
    }

    #[test]
    fn parses_backup_check_action() {
        let cli = Cli::try_parse_from(["cmsdl", "cms", "--check", "--use-backup"]).unwrap();
        assert!(cli.use_backup);
        assert!(matches!(cli.action().unwrap(), Action::Check));

        let with_range = Cli::try_parse_from([
            "cmsdl", "cms", "--check", "--use-backup", "--build-since", "1200",
        ])
        .unwrap();
        assert_eq!(with_range.build_since, Some(1200));
        assert!(with_range.action().is_ok());
    }

    #[test]
    fn backup_requires_check_or_download() {
        let cli = Cli::try_parse_from(["cmsdl", "cms", "--patch", "list", "--use-backup"])
            .unwrap();
        assert!(cli.action().is_err());

        let with_build_since_download = Cli::try_parse_from([
            "cmsdl", "cms", "--download", "/c", "--use-backup", "--build-since", "1200",
        ])
        .unwrap();
        assert!(with_build_since_download.action().is_err());
    }

    #[test]
    fn parses_backup_patch_action() {
        for region in ["cms", "cms_cw"] {
            let cli = Cli::try_parse_from([
                "cmsdl",
                region,
                "--patch",
                "latest",
                "/c",
                "--use-backup",
            ])
            .unwrap();
            assert!(cli.use_backup);
            match cli.action().unwrap() {
                Action::Patch(PatchAction::Apply { version, target }) => {
                    assert_eq!(version, "latest");
                    assert_eq!(target, PathBuf::from("/c"));
                }
                other => panic!("unexpected action: {other:?}"),
            }
        }
    }

    #[test]
    fn backup_patch_is_cms_only() {
        let cli =
            Cli::try_parse_from(["cmsdl", "tms", "--patch", "latest", "/c", "--use-backup"])
                .unwrap();
        assert!(cli.action().is_err());
    }

    #[test]
    fn backup_rejects_manual_region() {
        let cli = Cli::try_parse_from([
            "cmsdl",
            "manual",
            "--download",
            "https://mxdver0.jijiagames.com/a",
            "/c",
            "--use-backup",
            "--build",
            "1256",
        ])
        .unwrap();
        assert!(cli.action().is_err());
    }
}
