use std::path::Path;

use anyhow::{bail, Context, Result};

use crate::cli::Region;
use crate::cms;
use crate::cms_cw;
use crate::filter::FileFilter;
use crate::manual;
use crate::tms;

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Manifest file name served for the TMS/TMS QA regions.
const TMS_MANIFEST_FILE_NAME: &str = "productInfo.json";

/// Check for available updates from the given region.
///
/// When a `filter` is supplied the displayed file count and total size reflect
/// only the matching files.  When `verbose` is set, the matching file paths are
/// also listed.  Either condition requires fetching the full file list; without
/// either, only the lightweight summary is fetched.
///
/// When `json` is set, output is emitted as a single JSON object and all
/// informational messages are suppressed.  On failure `{}` is printed and the
/// function returns `Ok(())`.
pub fn check(region: Region, filter: Option<&FileFilter>, verbose: bool, json: bool, allow_insecure: bool, proxy: Option<&str>, build: Option<cms::BuildSelection>, build_since: Option<u32>, use_backup: bool) -> Result<()> {
    if build.is_some()
        && region != Region::Cms
        && region != Region::CmsCw
        && !use_backup
    {
        bail!("--build is only supported for region 'cms' (or 'cms_cw'), or with --use-backup");
    }

    if use_backup {
        return check_backup(
            region,
            filter,
            verbose,
            json,
            allow_insecure,
            proxy,
            build,
            build_since,
        );
    }

    if !json {
        println!("cmsdl {VERSION}: checking for updates from region '{region}'.");
    }

    // --build-since: list all builds from the given number to latest.
    if let Some(since) = build_since {
        if region != Region::Cms && region != Region::CmsCw {
            bail!("--build-since is only supported for region 'cms' (or 'cms_cw')");
        }
        if !json {
            println!("scanning builds {since}+...");
        }
        // Query the origin server and the backup mirrors at the same time. The
        // listing is the union: builds only present on the mirrors are shown
        // with `(backup)` in the LAST-MODIFIED column.
        let (origin_result, backup_result) = std::thread::scope(|scope| {
            let origin = scope.spawn(|| {
                if region == Region::CmsCw {
                    cms_cw::list_builds_since(allow_insecure, proxy, since)
                } else {
                    cms::list_builds_since(allow_insecure, proxy, since)
                }
            });
            let backup = scope.spawn(|| {
                crate::backup::available_builds(region, allow_insecure, proxy).map(|builds| {
                    builds
                        .into_iter()
                        .filter(|number| *number >= since)
                        .collect::<Vec<_>>()
                })
            });
            (
                origin.join().expect("origin build query panicked"),
                backup.join().expect("backup build query panicked"),
            )
        });

        let (origin_builds, backup_builds) = match (origin_result, backup_result) {
            (Ok(origin), Ok(backup)) => (origin, backup),
            (Ok(origin), Err(e)) => {
                crate::diagln!("warning: cannot query the backup mirrors: {e:#}");
                (origin, Vec::new())
            }
            (Err(e), Ok(backup)) => {
                crate::diagln!(
                    "warning: origin server build query failed ({e:#}); \
                     listing backup builds only."
                );
                (Vec::new(), backup)
            }
            (Err(origin_err), Err(backup_err)) => bail!(
                "failed to list builds from the origin server ({origin_err:#}) \
                 or the backup mirrors ({backup_err:#})"
            ),
        };

        let rows = merge_build_rows(region, origin_builds, backup_builds, allow_insecure, proxy);

        if rows.is_empty() {
            if json {
                println!("[]");
            } else {
                println!("no builds found from {since} onward.");
            }
            return Ok(());
        }
        if json {
            let list: Vec<serde_json::Value> = rows
                .iter()
                .map(|row| {
                    serde_json::json!({
                        "build": row.number,
                        "version": row.version,
                        "version_view": row.version_view,
                        "total_size": row.total_size,
                        "last_modified": row.last_modified.as_deref()
                            .and_then(http_date_to_unix),
                    })
                })
                .collect();
            println!("{}", serde_json::to_string(&list).unwrap_or_else(|_| "[]".into()));
        } else {
            println!();
            println!("{:<8}  {:<12}  {:<8}  {:<12}  {}", "BUILD", "VERSION", "VIEW", "SIZE", "LAST-MODIFIED");
            println!("{:<8}  {:<12}  {:<8}  {:<12}  {}", "-----", "-------", "----", "----", "-------------");
            for row in &rows {
                let modified = if row.from_backup {
                    "(backup)".to_owned()
                } else {
                    row.last_modified.clone().unwrap_or_else(|| "-".to_owned())
                };
                println!(
                    "{:<8}  {:<12}  {:<8}  {:<12}  {}",
                    row.number,
                    row.version,
                    row.version_view.as_deref().unwrap_or("-"),
                    human_readable_size(row.total_size),
                    modified,
                );
            }
            println!();
            println!("{} build(s) from {since} to {}.", rows.len(), rows.last().map(|row| row.number).unwrap_or(since));
        }
        return Ok(());
    }

    match region {
        Region::Cms | Region::CmsCw => {
            check_cms(region, filter, verbose, json, allow_insecure, proxy, build)?
        }
        region @ (Region::Tms | Region::TmsQa) => {
            let qa = region.is_tms_qa();
            if json {
                match tms::get_product_info_summary(allow_insecure, proxy, qa) {
                    Ok(info) => {
                        let output = serde_json::json!({
                            "region": region.code(),
                            "build": 0,
                            "version": info.version,
                            "files": info.file_count,
                            "total_size": info.total_size,
                        });
                        println!("{output}");
                    }
                    Err(_) => println!("{{}}"),
                }
            } else if verbose || filter.is_some() {
                let (info, entries) = tms::get_product_info_full(allow_insecure, proxy, qa)?;
                let (show_count, show_size) = filtered_totals(&entries, filter, info.file_count, info.total_size);
                println!("  product:    {}", info.product_name);
                println!("  version:    {}", info.version);
                println!("  files:      {show_count}");
                println!(
                    "  total size: {:.2} GB ({} bytes)",
                    show_size as f64 / 1_073_741_824.0,
                    with_thousands_separator(show_size)
                );
                if verbose {
                    println!();
                    print_matching_files(&entries, filter);
                }
            } else {
                let info = tms::get_product_info_summary(allow_insecure, proxy, qa)?;
                println!("  product:    {}", info.product_name);
                println!("  version:    {}", info.version);
                println!("  files:      {}", info.file_count);
                println!(
                    "  total size: {:.2} GB ({} bytes)",
                    info.total_size as f64 / 1_073_741_824.0,
                    with_thousands_separator(info.total_size)
                );
            }
        }
        Region::Manual => {
            bail!("--check is not supported for 'manual'; use --download with a URL instead")
        }
    }

    Ok(())
}

/// A single row of a `--build-since` listing, possibly merged from both the
/// origin server and the backup mirrors.
struct BuildRow {
    number: u32,
    version: String,
    version_view: Option<String>,
    total_size: u64,
    last_modified: Option<String>,
    /// Set when the build is only available from the backup mirrors.
    from_backup: bool,
}

/// Merge the official build list with the builds mirrored on the backup
/// servers.  Official metadata wins when a build exists in both; builds that
/// only exist on the mirrors are described using their mirrored manifest.
fn merge_build_rows(
    region: Region,
    origin: Vec<cms::BuildInfo>,
    backup_builds: Vec<u32>,
    allow_insecure: bool,
    proxy: Option<&str>,
) -> Vec<BuildRow> {
    let origin_numbers: Vec<u32> = origin.iter().map(|info| info.number).collect();
    let backup_only: Vec<u32> = backup_builds
        .into_iter()
        .filter(|number| !origin_numbers.contains(number))
        .collect();

    let mut rows: Vec<BuildRow> = origin
        .into_iter()
        .map(|info| BuildRow {
            number: info.number,
            version: info.version,
            version_view: info.version_view,
            total_size: info.total_size,
            last_modified: info.last_modified,
            from_backup: false,
        })
        .collect();

    if !backup_only.is_empty() {
        let mut manifests = Vec::with_capacity(backup_only.len());
        let mut meta = Vec::with_capacity(backup_only.len());
        for number in backup_only {
            let contents = match crate::backup::fetch_client_file_list(region, number, allow_insecure, proxy) {
                Ok(contents) => contents,
                Err(e) => {
                    crate::diagln!("warning: skipping backup-only build {number}: {e:#}");
                    continue;
                }
            };
            match cms::parse_client_file_list_with_paths(&contents) {
                Ok((info, _)) => {
                    meta.push((number, info.version, info.total_size));
                    manifests.push(contents);
                }
                Err(e) => crate::diagln!("warning: skipping backup-only build {number}: {e:#}"),
            }
        }

        let views = if region == Region::Cms {
            cms::resolve_version_views(allow_insecure, proxy, &manifests)
        } else {
            cms_cw::resolve_version_views(allow_insecure, proxy, &manifests)
        };

        rows.extend(
            meta.into_iter()
                .zip(views)
                .map(|((number, version, total_size), version_view)| BuildRow {
                    number,
                    version,
                    version_view,
                    total_size,
                    last_modified: None,
                    from_backup: true,
                }),
        );
    }

    rows.sort_by_key(|row| row.number);
    rows
}

/// Check a CMS/CMS CW build, falling back to the backup mirrors when the origin
/// server cannot serve it (e.g. a build that has been hidden).
///
/// The build line is marked `(backup)` when the manifest came from a mirror.
#[allow(clippy::too_many_arguments)]
fn check_cms(
    region: Region,
    filter: Option<&FileFilter>,
    verbose: bool,
    json: bool,
    allow_insecure: bool,
    proxy: Option<&str>,
    build: Option<cms::BuildSelection>,
) -> Result<()> {
    if json {
        match fetch_cms_index(region, allow_insecure, proxy, build) {
            Ok(index) => {
                println!(
                    "{}",
                    serde_json::json!({
                        "region": region.code(),
                        "build": index.info.build_number,
                        "version": index.info.version,
                        "version_view": index.info.local_version_view,
                        "files": index.info.file_count,
                        "total_size": index.info.total_size,
                    })
                );
            }
            Err(_) => println!("{{}}"),
        }
        return Ok(());
    }

    if build.is_none() {
        println!("scanning for the latest build version...");
    }

    let index = fetch_cms_index(region, allow_insecure, proxy, build)?;
    let info = &index.info;
    let (show_count, show_size) = if verbose || filter.is_some() {
        filtered_totals(&index.entries, filter, info.file_count, info.total_size)
    } else {
        (info.file_count, info.total_size)
    };
    let source = if index.from_backup { " (backup)" } else { "" };

    println!("  build:      {}{source}", info.build_number);
    println!("  version:    {}", info.version);
    if let Some(ref view) = info.local_version_view {
        println!("  view:       {view}");
    }
    println!("  files:      {show_count}");
    println!(
        "  total size: {:.2} GB ({} bytes)",
        show_size as f64 / 1_073_741_824.0,
        with_thousands_separator(show_size)
    );
    if verbose {
        println!();
        print_matching_files(&index.entries, filter);
    }

    Ok(())
}

/// A CMS/CMS CW client index plus where it came from.
struct CmsIndex {
    info: cms::ClientFileList,
    entries: Vec<(String, u64)>,
    /// `true` when the manifest was read from the backup mirrors.
    from_backup: bool,
}

/// Fetch a CMS/CMS CW client index from the origin server, falling back to the
/// backup mirrors when the origin request fails.
fn fetch_cms_index(
    region: Region,
    allow_insecure: bool,
    proxy: Option<&str>,
    build: Option<cms::BuildSelection>,
) -> Result<CmsIndex> {
    let origin = match region {
        Region::Cms => cms::get_client_file_list_full(allow_insecure, proxy, build),
        Region::CmsCw => cms_cw::get_client_file_list_full(allow_insecure, proxy, build),
        _ => bail!("CMS check fallback is only used for 'cms' and 'cms_cw'"),
    };

    let origin_err = match origin {
        Ok((info, entries)) => {
            return Ok(CmsIndex {
                info,
                entries,
                from_backup: false,
            })
        }
        Err(e) => e,
    };

    let number = match build {
        Some(cms::BuildSelection::Specific(number)) => number,
        _ => crate::backup::latest_build(region, allow_insecure, proxy)?.ok_or_else(|| {
            anyhow::anyhow!(
                "the origin server could not provide this build ({origin_err:#}) and no \
                 builds are mirrored for region '{region}'"
            )
        })?,
    };

    crate::diagln!(
        "warning: origin server check failed ({origin_err:#}); \
         falling back to the backup mirror for build {number}."
    );

    let contents = crate::backup::fetch_client_file_list(region, number, allow_insecure, proxy)
        .with_context(|| {
            format!(
                "the origin server could not provide this build ({origin_err:#}) and the \
                 backup mirror could not provide build {number}"
            )
        })?;
    let (mut info, entries) = match region {
        Region::Cms => cms::parse_client_file_list_with_view(allow_insecure, proxy, &contents)?,
        Region::CmsCw => {
            cms_cw::parse_client_file_list_with_view(allow_insecure, proxy, &contents)?
        }
        _ => bail!("CMS check fallback is only used for 'cms' and 'cms_cw'"),
    };
    info.build_number = number;

    Ok(CmsIndex {
        info,
        entries,
        from_backup: true,
    })
}

/// Check the backup manifest mirror (`--check --use-backup`).
///
/// Without `--build-since`, reports the newest mirrored build (or the one
/// selected with `--build`). With `--build-since` (cms/cms_cw only), lists the
/// mirrored builds from that number upward, fetching each manifest's version
/// and size.
#[allow(clippy::too_many_arguments)]
fn check_backup(
    region: Region,
    filter: Option<&FileFilter>,
    verbose: bool,
    json: bool,
    allow_insecure: bool,
    proxy: Option<&str>,
    build: Option<cms::BuildSelection>,
    build_since: Option<u32>,
) -> Result<()> {
    if let Some(since) = build_since {
        if !matches!(region, Region::Cms | Region::CmsCw) {
            bail!("--build-since is only supported for region 'cms' (or 'cms_cw')");
        }
        if !json {
            println!("scanning backup builds {since}+...");
        }
        let builds: Vec<u32> = crate::backup::available_builds(region, allow_insecure, proxy)?
            .into_iter()
            .filter(|number| *number >= since)
            .collect();
        if builds.is_empty() {
            if json {
                println!("[]");
            } else {
                println!("no builds found from {since} onward.");
            }
            return Ok(());
        }

        let mut builds_meta: Vec<(u32, String, u64)> = Vec::with_capacity(builds.len());
        let mut manifests: Vec<String> = Vec::with_capacity(builds.len());
        for number in builds {
            let contents =
                crate::backup::fetch_client_file_list(region, number, allow_insecure, proxy)?;
            let (info, _) = cms::parse_client_file_list_with_paths(&contents)?;
            builds_meta.push((number, info.version, info.total_size));
            manifests.push(contents);
        }

        // Resolve all display views with a single challenge-key request.
        let views = if region == Region::Cms {
            cms::resolve_version_views(allow_insecure, proxy, &manifests)
        } else {
            cms_cw::resolve_version_views(allow_insecure, proxy, &manifests)
        };

        let rows: Vec<(u32, String, Option<String>, u64)> = builds_meta
            .into_iter()
            .zip(views)
            .map(|((number, version, size), view)| (number, version, view, size))
            .collect();

        if json {
            let list: Vec<serde_json::Value> = rows
                .iter()
                .map(|(number, version, view, size)| {
                    serde_json::json!({
                        "build": number,
                        "version": version,
                        "version_view": view,
                        "total_size": size,
                        "last_modified": serde_json::Value::Null,
                    })
                })
                .collect();
            println!("{}", serde_json::to_string(&list).unwrap_or_else(|_| "[]".into()));
        } else {
            println!();
            println!("{:<8}  {:<12}  {:<8}  {:<12}", "BUILD", "VERSION", "VIEW", "SIZE");
            println!("{:<8}  {:<12}  {:<8}  {:<12}", "-----", "-------", "----", "----");
            for (number, version, view, size) in &rows {
                println!(
                    "{:<8}  {:<12}  {:<8}  {:<12}",
                    number,
                    version,
                    view.as_deref().unwrap_or("-"),
                    human_readable_size(*size)
                );
            }
            println!();
            println!(
                "{} backup build(s) from {since} to {}.",
                rows.len(),
                rows.last().map(|row| row.0).unwrap_or(since)
            );
        }
        return Ok(());
    }

    let number = resolve_backup_build(region, build, allow_insecure, proxy)?;

    match region {
        Region::Cms | Region::CmsCw => {
            let contents =
                crate::backup::fetch_client_file_list(region, number, allow_insecure, proxy)?;
            let (mut info, entries) = if region == Region::Cms {
                cms::parse_client_file_list_with_view(allow_insecure, proxy, &contents)?
            } else {
                cms_cw::parse_client_file_list_with_view(allow_insecure, proxy, &contents)?
            };
            info.build_number = number;

            if json {
                println!(
                    "{}",
                    serde_json::json!({
                        "region": region.code(),
                        "build": info.build_number,
                        "version": info.version,
                        "version_view": info.local_version_view,
                        "files": info.file_count,
                        "total_size": info.total_size,
                    })
                );
            } else if verbose || filter.is_some() {
                let (show_count, show_size) =
                    filtered_totals(&entries, filter, info.file_count, info.total_size);
                println!("  build:      {} (backup)", info.build_number);
                println!("  version:    {}", info.version);
                if let Some(ref view) = info.local_version_view {
                    println!("  view:       {view}");
                }
                println!("  files:      {show_count}");
                println!(
                    "  total size: {:.2} GB ({} bytes)",
                    show_size as f64 / 1_073_741_824.0,
                    with_thousands_separator(show_size)
                );
                if verbose {
                    println!();
                    print_matching_files(&entries, filter);
                }
            } else {
                println!("  build:      {} (backup)", info.build_number);
                println!("  version:    {}", info.version);
                if let Some(ref view) = info.local_version_view {
                    println!("  view:       {view}");
                }
                println!("  files:      {}", info.file_count);
                println!(
                    "  total size: {:.2} GB ({} bytes)",
                    info.total_size as f64 / 1_073_741_824.0,
                    with_thousands_separator(info.total_size)
                );
            }
        }
        region @ (Region::Tms | Region::TmsQa) => {
            let info = crate::backup::fetch_product_info(region, number, allow_insecure, proxy)?;
            let entries: Vec<(String, u64)> = info
                .files
                .iter()
                .map(|file| (file.path.clone(), file.size_in_bytes))
                .collect();
            let total_size: u64 = entries.iter().map(|(_, size)| *size).sum();

            if json {
                println!(
                    "{}",
                    serde_json::json!({
                        "region": region.code(),
                        "build": number,
                        "version": info.version,
                        "files": info.files.len(),
                        "total_size": total_size,
                    })
                );
            } else if verbose || filter.is_some() {
                let (show_count, show_size) =
                    filtered_totals(&entries, filter, info.files.len(), total_size);
                println!("  build:      {number} (backup)");
                println!("  product:    {}", info.product_name);
                println!("  version:    {}", info.version);
                println!("  files:      {show_count}");
                println!(
                    "  total size: {:.2} GB ({} bytes)",
                    show_size as f64 / 1_073_741_824.0,
                    with_thousands_separator(show_size)
                );
                if verbose {
                    println!();
                    print_matching_files(&entries, filter);
                }
            } else {
                println!("  build:      {number} (backup)");
                println!("  product:    {}", info.product_name);
                println!("  version:    {}", info.version);
                println!("  files:      {}", info.files.len());
                println!(
                    "  total size: {:.2} GB ({} bytes)",
                    total_size as f64 / 1_073_741_824.0,
                    with_thousands_separator(total_size)
                );
            }
        }
        Region::Manual => {
            bail!("--check is not supported for 'manual'; use --download with a URL instead")
        }
    }

    Ok(())
}

/// Resolve which mirrored build a backup operation refers to: the one given by
/// `--build`, or the newest mirrored build when it is omitted or `default`.
fn resolve_backup_build(
    region: Region,
    build: Option<cms::BuildSelection>,
    allow_insecure: bool,
    proxy: Option<&str>,
) -> Result<u32> {
    match build {
        Some(cms::BuildSelection::Specific(number)) => Ok(number),
        _ => crate::backup::latest_build(region, allow_insecure, proxy)?.ok_or_else(|| {
            anyhow::anyhow!("no builds are mirrored for region '{region}'")
        }),
    }
}

/// Print a download note to the console, or to the GUI log in GUI mode.
fn report_download_note(message: &str) {
    if crate::progress::dl_active() {
        crate::progress::dl_log(message);
    } else {
        println!("{message}");
    }
}

/// Print a download warning to stderr, or to the GUI log in GUI mode.
fn report_download_warning(message: &str) {
    if crate::progress::dl_active() {
        crate::progress::dl_log(message);
    } else {
        eprintln!("{message}");
    }
}

/// Resolve the CMS/CMS CW manifest for a download.
///
/// With `--use-backup`, or when the origin server cannot serve the requested
/// build (e.g. a hidden build), the manifest is read from the backup mirrors.
fn resolve_cms_download_manifest(
    region: Region,
    build: Option<cms::BuildSelection>,
    use_backup: bool,
    allow_insecure: bool,
    proxy: Option<&str>,
) -> Result<(u32, String)> {
    if use_backup {
        let number = resolve_backup_build(region, build, allow_insecure, proxy)?;
        report_download_note(&format!("using the backup manifest for build {number}."));
        return Ok((
            number,
            crate::backup::fetch_client_file_list(region, number, allow_insecure, proxy)?,
        ));
    }

    if build.is_none() {
        println!("scanning for the latest build version...");
    }

    let origin = match region {
        Region::Cms => cms::get_client_file_list_manifest(allow_insecure, proxy, build),
        Region::CmsCw => cms_cw::get_client_file_list_manifest(allow_insecure, proxy, build),
        _ => bail!("manifest resolution is only used for 'cms' and 'cms_cw'"),
    };

    match origin {
        Ok(manifest) => Ok(manifest),
        Err(origin_err) => {
            let number = match build {
                Some(cms::BuildSelection::Specific(number)) => number,
                _ => crate::backup::latest_build(region, allow_insecure, proxy)?.ok_or_else(|| {
                    anyhow::anyhow!(
                        "the origin server could not provide this build ({origin_err:#}) and no \
                         builds are mirrored for region '{region}'"
                    )
                })?,
            };
            report_download_warning(&format!(
                "warning: origin server download failed ({origin_err:#}); \
                 falling back to the backup mirror for build {number}."
            ));
            let contents =
                crate::backup::fetch_client_file_list(region, number, allow_insecure, proxy)
                    .with_context(|| {
                        format!(
                            "the origin server could not provide this build ({origin_err:#}) and \
                             the backup mirror could not provide build {number}"
                        )
                    })?;
            Ok((number, contents))
        }
    }
}

/// Resolve the TMS/TMS QA product manifest for a download.
///
/// With `--use-backup`, or when the origin server cannot be queried, the
/// manifest is read from the newest mirrored build.
fn resolve_tms_download_manifest(
    region: Region,
    build: Option<cms::BuildSelection>,
    use_backup: bool,
    allow_insecure: bool,
    proxy: Option<&str>,
) -> Result<crate::tms::ProductInfo> {
    let qa = region.is_tms_qa();

    if use_backup {
        let number = resolve_backup_build(region, build, allow_insecure, proxy)?;
        report_download_note(&format!("using the backup manifest for build {number}."));
        return crate::backup::fetch_product_info(region, number, allow_insecure, proxy);
    }

    let agent = crate::net::agent(allow_insecure, proxy);
    match tms::get_product_info(&agent, qa) {
        Ok(info) => Ok(info),
        Err(origin_err) => {
            let number = crate::backup::latest_build(region, allow_insecure, proxy)?
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "the origin server could not provide the TMS manifest ({origin_err:#}) \
                         and no builds are mirrored for region '{region}'"
                    )
                })?;
            report_download_warning(&format!(
                "warning: origin server download failed ({origin_err:#}); \
                 falling back to the backup mirror for build {number}."
            ));
            crate::backup::fetch_product_info(region, number, allow_insecure, proxy)
                .with_context(|| {
                    format!(
                        "the origin server could not provide the TMS manifest ({origin_err:#}) \
                         and the backup mirror could not provide build {number}"
                    )
                })
        }
    }
}

/// Return `(count, total_size)` for the subset of `entries` that match
/// `filter`, or the precomputed `(all_count, all_size)` when no filter is set.
fn filtered_totals(
    entries: &[(String, u64)],
    filter: Option<&FileFilter>,
    all_count: usize,
    all_size: u64,
) -> (usize, u64) {
    match filter {
        None => (all_count, all_size),
        Some(f) => {
            let count = entries.iter().filter(|(p, _)| f.matches(p)).count();
            let size = entries.iter().filter(|(p, _)| f.matches(p)).map(|(_, s)| *s).sum();
            (count, size)
        }
    }
}

/// Print the subset of `entries` whose paths match `filter` (or all entries
/// when `filter` is `None`).
fn print_matching_files(entries: &[(String, u64)], filter: Option<&FileFilter>) {
    let matched: Vec<&str> = entries
        .iter()
        .filter(|(p, _)| filter.map_or(true, |f| f.matches(p)))
        .map(|(p, _)| p.as_str())
        .collect();

    if matched.is_empty() {
        println!("no files match the given filter.");
    } else {
        println!("{} file(s){}:", matched.len(), if filter.is_some() { " match" } else { "" });
        for p in &matched {
            println!("  {p}");
        }
    }
}

/// Download the client for the given region into `path`.
///
/// When `wz_only` is set, only data files are downloaded (for CMS, paths under
/// `mxd/Data`).
///
/// When `filter` is given, only files whose path matches the filter are
/// downloaded.
///
/// When `allow_insecure` is set, TLS certificate verification is disabled for
/// all requests. When `proxy` is given, all requests are routed through it.
#[allow(clippy::too_many_arguments)]
pub fn download(
    region: Region,
    path: &Path,
    wz_only: bool,
    filter: Option<&FileFilter>,
    allow_insecure: bool,
    proxy: Option<&str>,
    build: Option<cms::BuildSelection>,
    use_backup: bool,
    purge_wz_files: bool,
    no_gui: bool,
    close_after_finishing: bool,
    maint_id: Option<u64>,
) -> Result<()> {
    if build.is_some()
        && !matches!(region, Region::Cms | Region::CmsCw)
        && !use_backup
    {
        bail!("--build is only supported for region 'cms' (or 'cms_cw'), or with --use-backup");
    }
    if region == Region::CmsCw && wz_only {
        bail!("--download-wz-only is not supported for region 'cms_cw'");
    }

    // Use the graphical downloader on Windows unless suppressed. The GUI shows
    // a progress window and downloads on a background thread; on non-Windows
    // platforms (or with --no-gui) the console downloader is used instead.
    let use_gui = cfg!(windows)
        && !no_gui
        && matches!(region, Region::Cms | Region::CmsCw | Region::Tms | Region::TmsQa);
    if use_gui {
        return crate::gui_downloader::run_gui_download(
            region,
            path,
            wz_only,
            filter,
            allow_insecure,
            proxy,
            build,
            use_backup,
            purge_wz_files,
            close_after_finishing,
            maint_id,
        );
    }

    println!(
        "cmsdl {VERSION}: downloading client for region '{region}' into '{}'.",
        path.display()
    );

    run_download_core(
        region,
        path,
        wz_only,
        filter,
        allow_insecure,
        proxy,
        build,
        use_backup,
        purge_wz_files,
    )
}

/// Perform the actual client download: create the target directory, drop an
/// `.incomplete_<region>` sentinel, run the region-specific download, and
/// remove the sentinel on success. Shared by the console path and the GUI
/// downloader's background thread.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_download_core(
    region: Region,
    path: &Path,
    wz_only: bool,
    filter: Option<&FileFilter>,
    allow_insecure: bool,
    proxy: Option<&str>,
    build: Option<cms::BuildSelection>,
    use_backup: bool,
    purge_wz_files: bool,
) -> Result<()> {
    // Prevent the system from sleeping while downloading.
    let _awake = crate::keep_awake::KeepAwake::new();

    // Ensure the target directory exists so the sentinel file can be placed inside it.
    std::fs::create_dir_all(path)
        .with_context(|| format!("failed to create target directory {}", path.display()))?;

    // Warn if downloading to a mechanical hard disk.
    if crate::is_hdd::is_hdd(path) {
        crate::plog!("warning: target drive is a mechanical hard disk (HDD); download may be slower than on an SSD.");
    }

    // Resolve the manifest before touching the target directory, so a missing
    // build fails cleanly (and can fall back to the backup mirrors).
    crate::progress::dl_scanning();
    let cms_manifest: Option<(u32, String)> = if matches!(region, Region::Cms | Region::CmsCw) {
        Some(resolve_cms_download_manifest(
            region,
            build,
            use_backup,
            allow_insecure,
            proxy,
        )?)
    } else {
        None
    };
    let tms_manifest: Option<crate::tms::ProductInfo> = if region.is_tms() {
        Some(resolve_tms_download_manifest(
            region,
            build,
            use_backup,
            allow_insecure,
            proxy,
        )?)
    } else {
        None
    };

    // Create a sentinel file that signals an in-progress or incomplete download.
    // It is removed only on success, so a leftover file indicates a failed run.
    let sentinel = path.join(format!(".incomplete_{region}"));
    std::fs::File::create(&sentinel)
        .with_context(|| format!("failed to create sentinel file {}", sentinel.display()))?;

    match region {
        Region::Cms => cms::download_client(
            path,
            wz_only,
            filter,
            allow_insecure,
            proxy,
            build,
            purge_wz_files,
            cms_manifest,
        )?,
        Region::CmsCw => cms_cw::download_client(
            path,
            wz_only,
            filter,
            allow_insecure,
            proxy,
            build,
            purge_wz_files,
            cms_manifest,
        )?,
        region @ (Region::Tms | Region::TmsQa) => tms::download_client(
            path,
            wz_only,
            filter,
            allow_insecure,
            proxy,
            purge_wz_files,
            region.is_tms_qa(),
            tms_manifest,
        )?,
        Region::Manual => {
            bail!("--download with 'manual' requires a URL; use `cmsdl manual --download <url> <dir>`")
        }
    }

    std::fs::remove_file(&sentinel)
        .with_context(|| format!("failed to remove sentinel file {}", sentinel.display()))?;

    Ok(())
}

/// Download the BitTorrent file for the latest version of the given region.
///
/// Only the TMS and TMS QA regions publish a torrent file.
pub fn get_bit_torrent(
    region: Region,
    output: Option<&Path>,
    allow_insecure: bool,
    proxy: Option<&str>,
) -> Result<()> {
    match region {
        region @ (Region::Tms | Region::TmsQa) => {
            println!("cmsdl {VERSION}: fetching torrent file for region '{region}'.");
            tms::download_torrent(output, allow_insecure, proxy, region.is_tms_qa())?;
        }
        Region::Cms | Region::CmsCw => {
            bail!("region '{region}' does not publish a BitTorrent file");
        }
        Region::Manual => {
            bail!("--get-bit-torrent is not supported for 'manual'");
        }
    }

    Ok(())
}

/// Save the region's manifest file to `path`.
///
/// `cms` and `cms_cw` save `client_all_files_list.dat`, with the build chosen
/// by `build` (the latest build when `None`); `tms` and `tms_qa` save
/// `productInfo.json`. When `path` is an existing directory (or ends with a
/// path separator) the file keeps its own name inside it. Any existing
/// destination file is overwritten.
pub fn save_manifest(
    region: Region,
    path: &Path,
    allow_insecure: bool,
    proxy: Option<&str>,
    build: Option<cms::BuildSelection>,
) -> Result<()> {
    if build.is_some() && region != Region::Cms && region != Region::CmsCw {
        bail!("--build is only supported for region 'cms' (or 'cms_cw')");
    }

    println!("cmsdl {VERSION}: saving manifest for region '{region}'.");

    let (file_name, bytes): (&str, Vec<u8>) = match region {
        Region::Cms => (
            cms::CLIENT_FILE_LIST_FILE_NAME,
            cms::get_client_file_list_contents(allow_insecure, proxy, build)?.into_bytes(),
        ),
        Region::CmsCw => (
            cms::CLIENT_FILE_LIST_FILE_NAME,
            cms_cw::get_client_file_list_contents(allow_insecure, proxy, build)?.into_bytes(),
        ),
        region @ (Region::Tms | Region::TmsQa) => (
            TMS_MANIFEST_FILE_NAME,
            tms::get_product_info_bytes(allow_insecure, proxy, region.is_tms_qa())?,
        ),
        Region::Manual => {
            bail!("--save-manifest is not supported for 'manual'")
        }
    };

    let dest = resolve_manifest_output(path, file_name);
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("failed to create directory {}", parent.display()))?;
        }
    }
    std::fs::write(&dest, &bytes)
        .with_context(|| format!("failed to write manifest to {}", dest.display()))?;

    println!("saved {} ({} bytes) to {}", file_name, bytes.len(), dest.display());
    Ok(())
}

/// Check whether a file exists on the CMS/CMS CW download server and print its
/// size and last-modified date.
///
/// With `build_end` set, every build in `build..=build_end` is probed in
/// parallel and only the builds where the file exists are listed. Exits with
/// status 1 when the file is not found in any probed build.
pub fn sniff(
    region: Region,
    file: &str,
    build: u32,
    build_end: Option<u32>,
    version: &str,
    allow_insecure: bool,
    proxy: Option<&str>,
) -> Result<()> {
    use std::sync::atomic::{AtomicU32, Ordering};

    let probe = move || -> Result<Vec<(u32, Result<Option<cms::SniffResult>>)>> {
        let agent = cms::metadata_agent(allow_insecure, proxy);
        let challenge =
            cms::get_challenge_key(&agent).context("failed to obtain challenge code")?;
        let last = build_end.unwrap_or(build);
        let next = AtomicU32::new(build);
        let results = std::sync::Mutex::new(Vec::new());
        let workers = if build_end.is_some() { 8 } else { 1 };
        // The active region config is process-global, so worker threads see it.
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| loop {
                    let n = next.fetch_add(1, Ordering::SeqCst);
                    if n > last || n < build {
                        break;
                    }
                    let mut r = cms::sniff_file(&agent, &challenge, n, version, file);
                    // Retry transport errors a few times; 403/404 is a definite answer.
                    for _ in 0..3 {
                        if r.is_ok() {
                            break;
                        }
                        r = cms::sniff_file(&agent, &challenge, n, version, file);
                    }
                    results.lock().unwrap().push((n, r));
                });
            }
        });
        let mut v = results.into_inner().unwrap();
        v.sort_by_key(|(n, _)| *n);
        Ok(v)
    };
    let results = match region {
        Region::Cms => probe()?,
        Region::CmsCw => cms::with_config(cms_cw::CW_CONFIG, probe)?,
        _ => bail!("--sniffer is only supported for region 'cms' (or 'cms_cw')"),
    };

    let ranged = build_end.is_some();
    let mut found = 0usize;
    for (n, r) in &results {
        match r {
            Ok(Some(r)) => {
                found += 1;
                if ranged {
                    println!("build {n}: exists, {} bytes ({}), last modified {}",
                        r.size, human_size(r.size), r.last_modified.as_deref().unwrap_or("unknown"));
                } else {
                    println!("file: {file}");
                    println!("exists: yes");
                    println!("size: {} bytes ({})", r.size, human_size(r.size));
                    println!("last modified: {}", r.last_modified.as_deref().unwrap_or("unknown"));
                }
            }
            Ok(None) if !ranged => {
                println!("file: {file}");
                println!("exists: no");
            }
            Ok(None) => {}
            Err(e) => eprintln!("build {n}: error: {e}"),
        }
    }
    if ranged {
        println!("{found} of {} build(s) contain {file}.", results.len());
    }
    if found == 0 {
        std::process::exit(1);
    }
    Ok(())
}
fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 { format!("{bytes} B") } else { format!("{value:.2} {}", UNITS[unit]) }
}
/// Regenerate the CMS/CMS CW client file list from a local client directory.
///
/// The output path may be an existing directory (or end with a path separator),
/// in which case `client_all_files_list.dat` is written inside it. Any existing
/// destination file is overwritten.
pub fn generate_manifest(
    region: Region,
    client_dir: &Path,
    output: &Path,
    build: u32,
) -> Result<()> {
    let dest = resolve_manifest_output(output, cms::CLIENT_FILE_LIST_FILE_NAME);

    println!(
        "cmsdl {VERSION}: generating manifest for region '{region}' from '{}'.",
        client_dir.display()
    );

    match region {
        Region::Cms => cms::generate_manifest(client_dir, build, &dest)?,
        Region::CmsCw => cms_cw::generate_manifest(client_dir, build, &dest)?,
        _ => bail!("--generate-manifest is only supported for region 'cms' or 'cms_cw'"),
    }

    Ok(())
}

/// Save one manifest per available build from `since` upward (CMS/CMS CW).
///
/// Each manifest is written to `<path>/<build>/client_all_files_list.dat`;
/// existing files are overwritten. Builds that do not exist on the server are
/// skipped.
pub fn save_manifests_since(
    region: Region,
    path: &Path,
    since: u32,
    allow_insecure: bool,
    proxy: Option<&str>,
) -> Result<()> {
    if path.exists() && !path.is_dir() {
        bail!("'{}' is not a directory", path.display());
    }

    println!(
        "cmsdl {VERSION}: saving manifests for region '{region}' from build {since}."
    );

    let saved = match region {
        Region::Cms => cms::save_manifests_since(since, path, allow_insecure, proxy)?,
        Region::CmsCw => cms_cw::save_manifests_since(since, path, allow_insecure, proxy)?,
        _ => bail!(
            "--build-since with --save-manifest is only supported for region 'cms' (or 'cms_cw')"
        ),
    };

    if saved.is_empty() {
        println!("no builds found from {since} onward; nothing saved.");
    } else {
        println!(
            "saved {} manifest(s) (builds {} to {}) under '{}'.",
            saved.len(),
            saved[0],
            saved[saved.len() - 1],
            path.display()
        );
    }
    Ok(())
}

/// Resolve the destination for a saved manifest.
///
/// A path that is an existing directory, or that ends with a path separator, is
/// treated as a directory and the manifest keeps its own name inside it.
/// Otherwise the path is taken as the full destination file path.
fn resolve_manifest_output(path: &Path, file_name: &str) -> std::path::PathBuf {
    let ends_with_separator = {
        let s = path.to_string_lossy();
        s.ends_with('/') || s.ends_with('\\')
    };
    if path.is_dir() || ends_with_separator {
        path.join(file_name)
    } else {
        path.to_path_buf()
    }
}

/// List the published incremental patches for the given region.
///
/// Only the CMS region publishes patch metadata.
///
/// When `json` is true, output is a JSON array of objects with `from`, `to`,
/// `version_view`, and `size` (bytes; `null` if unavailable) fields.
pub fn patch_list(
    region: Region,
    allow_insecure: bool,
    proxy: Option<&str>,
    json: bool,
) -> Result<()> {
    match region {
        Region::Cms | Region::CmsCw => {
            let is_cw = region == Region::CmsCw;
            if !json {
                println!("cmsdl {VERSION}: listing patches for region '{region}'.");
            }
            let data = if is_cw {
                cms_cw::get_patch_data(allow_insecure, proxy)?
            } else {
                cms::get_patch_data(allow_insecure, proxy)?
            };
            let patches = &data.packages;

            if patches.is_empty() {
                if json {
                    println!("[]");
                } else {
                    println!("no patches published.");
                }
                return Ok(());
            }

            let agent = cms::metadata_agent(allow_insecure, proxy);
            let challenge = if is_cw {
                cms_cw::get_challenge_key(&agent).context("failed to obtain challenge code")?
            } else {
                cms::get_challenge_key(&agent).context("failed to obtain challenge code")?
            };

            let get_size = |p: &cms::PatchPackage| -> Option<u64> {
                if is_cw {
                    cms_cw::get_patch_total_size(&agent, &challenge, &data.base_url, &p.file_list_url).ok()
                } else {
                    cms::get_patch_total_size(&agent, &challenge, &data.base_url, &p.file_list_url).ok()
                }
            };

            if json {
                let list: Vec<serde_json::Value> = patches
                    .iter()
                    .map(|p| {
                        serde_json::json!({
                            "from": p.from,
                            "to": p.to,
                            "version_view": p.version_view,
                            "size": get_size(p),
                        })
                    })
                    .collect();
                println!(
                    "{}",
                    serde_json::to_string(&list).unwrap_or_else(|_| "[]".into())
                );
            } else {
                println!();
                println!(
                    "{:<12}  {:<12}  {:<12}  {}",
                    "FROM", "TO", "PATCH SIZE", "VERSION VIEW"
                );
                println!(
                    "{:<12}  {:<12}  {:<12}  {}",
                    "----", "--", "----------", "------------"
                );
                for p in patches {
                    let size_str = get_size(p)
                        .map(|s| crate::progress::format_size(s))
                        .unwrap_or_else(|| "?".to_string());
                    println!(
                        "{:<12}  {:<12}  {:<12}  {}",
                        p.from, p.to, size_str, p.version_view
                    );
                }
                println!();
                println!("{} patch(es) total.", patches.len());
            }
        }
        Region::Tms | Region::TmsQa => {
            bail!("region '{region}' does not publish patch metadata");
        }
        Region::Manual => {
            bail!("--patch is not supported for 'manual'");
        }
    }

    Ok(())
}

/// Apply incremental patches up to `version` (or `latest`) into `target`.
///
/// When `launch_after` is set, the client is launched once patching completes
/// successfully. When `lrhook` is also set, the client is launched through
/// rslocalehook if its files are present. Only the CMS region supports
/// patching. With `use_backup` (cms/cms_cw), corrupted files are repaired from
/// the backup mirror manifest matching the target version.
pub fn patch_apply(
    region: Region,
    version: &str,
    target: &Path,
    launch_after: bool,
    allow_insecure: bool,
    proxy: Option<&str>,
    purge_wz_files: bool,
    lrhook: bool,
    no_gui: bool,
    close_after_finishing: bool,
    keep_old_wz_files: bool,
    maint_id: Option<u64>,
    use_backup: bool,
) -> Result<()> {
    match region {
        Region::Cms => {
            patch_apply_cms(target, version, launch_after, allow_insecure, proxy, purge_wz_files, lrhook, no_gui, close_after_finishing, keep_old_wz_files, region, maint_id, use_backup)?;
        }
        Region::CmsCw => {
            patch_apply_cms_cw(target, version, launch_after, allow_insecure, proxy, purge_wz_files, no_gui, close_after_finishing, keep_old_wz_files, region, maint_id, use_backup)?;
        }
        region @ (Region::Tms | Region::TmsQa) => {
            patch_apply_tms(target, version, launch_after, allow_insecure, proxy, purge_wz_files, no_gui, close_after_finishing, region, maint_id)?;
        }
        Region::Manual => {
            bail!("--patch is not supported for 'manual'");
        }
    }

    Ok(())
}

/// Apply a local `.patch` file directly to a client directory (TMS format).
pub fn patch_file(
    region: Region,
    patch_path: &Path,
    target_dir: &Path,
    purge_wz_files: bool,
) -> Result<()> {
    if !region.is_tms() {
        bail!("--patch-file is only supported for regions 'tms' and 'tms_qa'");
    }
    println!(
        "cmsdl {VERSION}: applying patch file '{}' to '{}'.",
        patch_path.display(),
        target_dir.display()
    );
    crate::tms_patch::apply_patch_file(target_dir, patch_path, purge_wz_files)?;
    crate::nxoverlay::clear_nxoverlay();
    Ok(())
}

/// Console-mode gate for `--launch-after-patching`: when a Windows update is
/// already staged or installed and waiting to finish (usually a restart owed),
/// launching the game would only be cut short by the pending restart. Tells the
/// user, opens the Windows Update page and returns `true` so the caller skips
/// the launch.
///
/// The GUI patcher does not use this: it holds its window open instead (see
/// `gui_patch::run_patch_flow`).
fn skip_launch_for_pending_update() -> bool {
    if !crate::win_update::pending_updates() {
        return false;
    }
    println!(
        "cmsdl {VERSION}: a Windows update is pending, so the game will not be \
         launched now. Opening the Windows Update settings page - finish the \
         update (restarting if asked), then launch the game again."
    );
    if let Err(e) = crate::win_update::open_settings() {
        eprintln!("warning: could not open the Windows Update settings page: {e:#}");
    }
    true
}

/// Shared patch-apply logic for the CMS region (supports `--lrhook`).
#[allow(clippy::too_many_arguments)]
fn patch_apply_cms(
    target: &Path,
    version: &str,
    launch_after: bool,
    allow_insecure: bool,
    proxy: Option<&str>,
    purge_wz_files: bool,
    lrhook: bool,
    no_gui: bool,
    close_after_finishing: bool,
    keep_old_wz_files: bool,
    region: Region,
    maint_id: Option<u64>,
    use_backup: bool,
) -> Result<()> {
    let sentinel = target.join(format!(".incomplete_{region}"));
    if sentinel.exists() {
        println!(
            "cmsdl {VERSION}: incomplete download marker detected at '{}'; \
             performing a full client download instead of patching.",
            sentinel.display()
        );
        download(Region::Cms, target, false, None, allow_insecure, proxy, None, use_backup, false, no_gui, false, None)?;
        create_shortcut(Region::Cms, target, lrhook, no_gui, close_after_finishing)?;
        if launch_after && !skip_launch_for_pending_update() {
            crate::cms_patch::launch_client(target, lrhook)?;
        }
        return Ok(());
    }

    let use_gui = cfg!(windows) && !no_gui;
    if use_gui {
        return crate::gui_patch::run_gui_patch(
            target, version, launch_after, allow_insecure, proxy, purge_wz_files, lrhook,
            close_after_finishing, keep_old_wz_files, region, maint_id, use_backup,
        );
    }

    println!(
        "cmsdl {VERSION}: patching region '{region}' client at '{}' up to '{version}'.",
        target.display()
    );
    let outcome = crate::cms_patch::apply_patches(region, target, version, allow_insecure, proxy, purge_wz_files, keep_old_wz_files, use_backup)?;
    if matches!(outcome, crate::cms_patch::PatchOutcome::Updated) {
        crate::nxoverlay::clear_nxoverlay();
    }
    if launch_after && !skip_launch_for_pending_update() {
        crate::cms_patch::launch_client(target, lrhook)?;
    }
    Ok(())
}

/// Shared patch-apply logic for the CMS CW region (no `--lrhook` support).
#[allow(clippy::too_many_arguments)]
fn patch_apply_cms_cw(
    target: &Path,
    version: &str,
    launch_after: bool,
    allow_insecure: bool,
    proxy: Option<&str>,
    purge_wz_files: bool,
    no_gui: bool,
    close_after_finishing: bool,
    keep_old_wz_files: bool,
    region: Region,
    maint_id: Option<u64>,
    use_backup: bool,
) -> Result<()> {
    if keep_old_wz_files {
        bail!("--keep-old-wz-files is not supported for region 'cms_cw'");
    }

    let sentinel = target.join(format!(".incomplete_{region}"));
    if sentinel.exists() {
        println!(
            "cmsdl {VERSION}: incomplete download marker detected at '{}'; \
             performing a full client download instead of patching.",
            sentinel.display()
        );
        download(Region::CmsCw, target, false, None, allow_insecure, proxy, None, use_backup, false, no_gui, false, None)?;
        create_shortcut(Region::CmsCw, target, false, no_gui, close_after_finishing)?;
        if launch_after && !skip_launch_for_pending_update() {
            cms_cw::launch_client(target)?;
        }
        return Ok(());
    }

    let use_gui = cfg!(windows) && !no_gui;
    if use_gui {
        return crate::gui_patch::run_gui_patch(
            target, version, launch_after, allow_insecure, proxy, purge_wz_files, false,
            close_after_finishing, keep_old_wz_files, region, maint_id, use_backup,
        );
    }

    println!(
        "cmsdl {VERSION}: patching region '{region}' client at '{}' up to '{version}'.",
        target.display()
    );
    let outcome = crate::cms::with_config(cms_cw::CW_CONFIG, || {
        crate::cms_patch::apply_patches(region, target, version, allow_insecure, proxy, purge_wz_files, keep_old_wz_files, use_backup)
    })?;
    if matches!(outcome, crate::cms_patch::PatchOutcome::Updated) {
        crate::nxoverlay::clear_nxoverlay();
    }
    if launch_after && !skip_launch_for_pending_update() {
        cms_cw::launch_client(target)?;
    }
    Ok(())
}

/// Shared patch-apply logic for the TMS region.
#[allow(clippy::too_many_arguments)]
fn patch_apply_tms(
    target: &Path,
    version: &str,
    launch_after: bool,
    allow_insecure: bool,
    proxy: Option<&str>,
    purge_wz_files: bool,
    no_gui: bool,
    close_after_finishing: bool,
    region: Region,
    maint_id: Option<u64>,
) -> Result<()> {
    // Check for an interrupted full-client download first.
    let sentinel = target.join(format!(".incomplete_{region}"));
    if sentinel.exists() {
        println!(
            "cmsdl {VERSION}: incomplete download marker detected at '{}'; \
             performing a full client download instead of patching.",
            sentinel.display()
        );
        // Clean up any leftover repair sentinel too.
        let _ = std::fs::remove_file(target.join("Data/.incomplete"));
        download(region, target, false, None, allow_insecure, proxy, None, false, false, no_gui, false, None)?;
        return Ok(());
    }

    // Check for an interrupted repair (patch was applied but repair didn't
    // finish).  A leftover Data/.incomplete means the Data directory is in an
    // inconsistent state - download the full client from scratch.
    let repair_sentinel = target.join("Data/.incomplete");
    if repair_sentinel.exists() {
        println!(
            "cmsdl {VERSION}: incomplete repair marker detected at '{}'; \
             performing a full client download instead of patching.",
            repair_sentinel.display()
        );
        // Remove the sentinel now so the full download won't trip over it.
        let _ = std::fs::remove_file(&repair_sentinel);
        download(region, target, false, None, allow_insecure, proxy, None, false, false, no_gui, false, None)?;
        return Ok(());
    }

    let use_gui = cfg!(windows) && !no_gui;
    if use_gui {
        // TMS: no lrhook, no keep_old_wz_files support.
        return crate::gui_patch::run_gui_patch(
            target, version, launch_after, allow_insecure, proxy, purge_wz_files, false,
            close_after_finishing, false, region, maint_id, false,
        );
    }

    // Console mode.
    println!(
        "cmsdl {VERSION}: patching region '{region}' client at '{}' up to '{version}'.",
        target.display()
    );
    let outcome = crate::tms_patch::apply_patches(
        target,
        version,
        allow_insecure,
        proxy,
        purge_wz_files,
        region.is_tms_qa(),
    )?;
    if matches!(outcome, crate::tms_patch::PatchOutcome::Updated) {
        crate::nxoverlay::clear_nxoverlay();
    }
    Ok(())
}

/// Download a single file from a CMS CDN URL (manual mode).
pub fn manual_download(
    url: &str,
    target_dir: &Path,
    output: Option<&Path>,
    dry_run: bool,
    verbose: bool,
    allow_insecure: bool,
    proxy: Option<&str>,
) -> Result<()> {
    manual::manual_download(url, target_dir, output, dry_run, verbose, allow_insecure, proxy)
}

/// Create a launcher shortcut for the CMS client at `target_path`.
///
/// Only supported for the CMS region on Windows. When `lrhook` is true and
/// rslocalehook files are present, the shortcut will include `--lrhook` so
/// subsequent patch-and-launch operations also use rslocalehook.
pub fn create_shortcut(region: Region, target_path: &Path, lrhook: bool, no_gui: bool, close_after_finishing: bool) -> Result<()> {
    match region {
        Region::Cms => cms::create_shortcut(target_path, lrhook, no_gui, close_after_finishing)?,
        Region::CmsCw => cms_cw::create_shortcut(target_path, lrhook, no_gui, close_after_finishing)?,
        Region::Tms | Region::TmsQa => {
            bail!("region '{region}' does not support shortcut creation")
        }
        Region::Manual => bail!("--create-shortcut is not supported for 'manual'"),
    }
    Ok(())
}

/// Format an integer with `,` thousands separators (e.g. `70776930990` -> `70,776,930,990`).
fn with_thousands_separator(value: u64) -> String {
    let digits = value.to_string();
    let len = digits.len();
    let mut out = String::with_capacity(len + len / 3);

    for (i, ch) in digits.chars().enumerate() {
        if i != 0 && (len - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }

    out
}

/// Format a byte count in human-readable form (e.g. `12.34 GB`).
fn human_readable_size(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit_idx = 0;
    while size >= 1024.0 && unit_idx < UNITS.len() - 1 {
        size /= 1024.0;
        unit_idx += 1;
    }
    if unit_idx == 0 {
        format!("{} B", bytes)
    } else {
        format!("{:.2} {}", size, UNITS[unit_idx])
    }
}

/// Parse an HTTP-date string (RFC 2822) into a Unix timestamp.
/// Returns `None` when parsing fails.
fn http_date_to_unix(s: &str) -> Option<i64> {
    let dt = chrono::DateTime::parse_from_rfc2822(s).ok()?;
    Some(dt.timestamp())
}
