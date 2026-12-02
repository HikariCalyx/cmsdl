//! GUI front-end for `cmsdl cms --patch <version> <dir>`.
//!
//! Runs the patch on a background thread while a layered window shows progress
//! (see [`crate::gui`]). All detailed procedure output is written to
//! `<target>/cmsdl_patcher.log`. Falls back to the console patcher when the
//! GUI is unavailable (non-Windows or `--no_gui`).

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{bail, Result};

use crate::cli::Region;
use crate::gui::{self, UiModel};
use crate::gui_downloader::format_eta;
use crate::locale::{is_network_connect_error, tr, tr_error};
use crate::maintenance;
use crate::progress::{self, format_speed, Reporter};

/// Prefix of the development-only diagnostic lines in the patch log.
///
/// `[gui-debug]` lines exist to trace reporter wiring while working on the GUI;
/// [`GuiReporter::log`] drops them in release builds so the user-facing
/// `cmsdl_patcher.log` only contains the actual patch procedure.
const GUI_DEBUG_PREFIX: &str = "[gui-debug]";

/// Download/repair context used to compute transfer speed.
struct SpeedState {
    last: Instant,
    last_bytes: u64,
    speed: f64,
}

impl SpeedState {
    fn reset() -> Self {
        SpeedState { last: Instant::now(), last_bytes: 0, speed: 0.0 }
    }

    /// Update with the latest cumulative byte count; returns current speed.
    fn tick(&mut self, downloaded: u64) -> f64 {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f64();
        if dt >= 0.3 {
            let db = downloaded.saturating_sub(self.last_bytes) as f64;
            self.speed = db / dt;
            self.last = now;
            self.last_bytes = downloaded;
        }
        self.speed
    }
}

/// Current download package context (index/count/total bytes).
#[derive(Default, Clone)]
struct DownloadCtx {
    index: usize,
    count: usize,
    total: u64,
    /// Current client version (stored by `installing`, used for TMS label).
    cur_ver: String,
    /// Target version (stored by `installing`, used for TMS label).
    tgt_ver: String,
}

struct LogState {
    file: Option<File>,
    buffer: Vec<String>,
    path: PathBuf,
}

/// The GUI reporter: maps progress events onto the shared [`UiModel`], and
/// writes the detailed procedure to the log file.
pub struct GuiReporter {
    ui: Arc<Mutex<UiModel>>,
    log: Mutex<LogState>,
    dl: Mutex<DownloadCtx>,
    speed: Mutex<SpeedState>,
    last_ui: Mutex<Instant>,
    repair_total_bytes: Mutex<u64>,
    /// Byte total announced by `begin_apply` for the current apply phase.
    /// Non-zero means the bar is driven by [`Reporter::apply_bytes`] instead of
    /// the per-file progress (patch parts differ wildly in size).
    apply_bytes_total: Mutex<u64>,
    /// When true, the download label uses the TMS-specific format string
    /// (`gui-patcher-downloading-update-tms`) showing version numbers instead
    /// of the generic package index/count/speed format.
    is_tms: bool,
}

impl GuiReporter {
    fn new(ui: Arc<Mutex<UiModel>>, log_path: PathBuf, is_tms: bool) -> Self {
        GuiReporter {
            ui,
            log: Mutex::new(LogState { file: None, buffer: Vec::new(), path: log_path }),
            dl: Mutex::new(DownloadCtx::default()),
            speed: Mutex::new(SpeedState::reset()),
            last_ui: Mutex::new(Instant::now()),
            repair_total_bytes: Mutex::new(0),
            apply_bytes_total: Mutex::new(0),
            is_tms,
        }
    }

    fn set_label1(&self, text: String) {
        if let Ok(mut m) = self.ui.lock() {
            m.label1 = text;
        }
    }

    fn set_label2(&self, text: String) {
        if let Ok(mut m) = self.ui.lock() {
            m.label2 = text;
        }
    }

    fn set_label3(&self, text: String) {
        if let Ok(mut m) = self.ui.lock() {
            m.label3 = text;
        }
    }

    fn set_progress(&self, ratio: f32) {
        if let Ok(mut m) = self.ui.lock() {
            m.progress = ratio.clamp(0.0, 1.0);
        }
    }

    /// Throttle helper: returns true at most every ~100ms.
    fn should_update_ui(&self) -> bool {
        let mut last = self.last_ui.lock().unwrap();
        if last.elapsed().as_millis() >= 100 {
            *last = Instant::now();
            true
        } else {
            false
        }
    }

    /// Open the log file (append) and flush any buffered lines. Called when an
    /// update is confirmed (see requirement: log is created when an update is
    /// found). A timestamped header separates successive runs.
    fn open_log(&self) {
        let mut st = self.log.lock().unwrap();
        if st.file.is_some() {
            return;
        }
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&st.path) {
            let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
            let _ = writeln!(f, "\n===== cmsdl patch session {ts} =====");
            for line in st.buffer.drain(..) {
                let _ = writeln!(f, "{line}");
            }
            st.file = Some(f);
        }
    }
}

impl Reporter for GuiReporter {
    fn log(&self, line: &str) {
        // Development diagnostics are kept in debug builds only.
        if !cfg!(debug_assertions) && line.starts_with(GUI_DEBUG_PREFIX) {
            return;
        }
        let mut st = self.log.lock().unwrap();
        match st.file.as_mut() {
            Some(f) => { let _ = writeln!(f, "{line}"); }
            None => st.buffer.push(line.to_string()),
        }
    }

    fn scanning(&self) {
        self.log("[gui-debug] Reporter::scanning() called");
        self.set_label2(tr("gui-patcher-scanning-update", &[]));
        self.set_label1(String::new());
        self.set_label3(String::new());
        self.set_progress(0.0);
    }

    fn installing(&self, current: &str, target: &str) {
        self.log(&format!("[gui-debug] Reporter::installing({}, {})", current, target));
        // An update was found: create/append the log file now.
        self.open_log();
        // TMS versions are bare numbers (e.g. "280") - prepend "V".
        let cur_display = if self.is_tms { format!("V{current}") } else { current.to_string() };
        let tgt_display = if self.is_tms { format!("V{target}") } else { target.to_string() };
        self.set_label2(tr("gui-patcher-installing-update-from-nospeed", &[&cur_display, &tgt_display]));
        self.set_label3(String::new());
        self.set_progress(0.0);
        // Store display versions for the download label and label2 updates.
        {
            let mut dl = self.dl.lock().unwrap();
            dl.cur_ver = cur_display;
            dl.tgt_ver = tgt_display;
        }
    }

    fn begin_download(&self, index: usize, count: usize, total: u64) {
        self.log(&format!("[gui-debug] Reporter::begin_download(idx={}, cnt={}, total={})", index, count, total));
        {
            let mut dl = self.dl.lock().unwrap();
            dl.index = index;
            dl.count = count;
            dl.total = total;
        } // release dl lock before render_download needs it
        *self.speed.lock().unwrap() = SpeedState::reset();
        self.set_label3(String::new());
        self.set_progress(0.0);
        // Show the label immediately with a 0 speed.
        self.render_download(0);
    }

    fn download_progress(&self, downloaded: u64) {
        let total = self.dl.lock().unwrap().total;
        if total > 0 {
            self.set_progress(downloaded as f32 / total as f32);
        }
        // Always render the final tick so the speed indicator is dropped the
        // moment the download completes.
        let finished = total > 0 && downloaded >= total;
        if finished || self.should_update_ui() {
            self.render_download(downloaded);
        }
    }

    fn loading_patch(&self) {
        self.log("[gui-debug] Reporter::loading_patch()");
        // The downloaded patch is being read & decompressed before the
        // pre-patch checksum phase begins (the short pause after the
        // download bar reaches 100%).
        self.set_label1(tr("gui-patcher-loading-patch", &[]));
        self.set_label3(String::new());
    }

    fn minor_patch(&self, version: &str, total: u64) {
        self.log(&format!(
            "[gui-debug] Reporter::minor_patch({version}, total={total})"
        ));
        // After the client is up to date, a standalone executable hotfix
        // (ExePatch.dat → MapleStory.exe) is fetched. Reset the speed
        // estimator and the bar so the download progress renders fresh. The
        // version is kept for the title line while it downloads.
        {
            let mut dl = self.dl.lock().unwrap();
            dl.cur_ver = version.to_string();
        }
        *self.speed.lock().unwrap() = SpeedState::reset();
        self.set_label2(tr("gui-patcher-minor-patch-title", &[version]));
        self.set_label1(tr(
            "gui-patcher-minor-patch-progress",
            &[&progress::format_size(0), &progress::format_size(total)],
        ));
        self.set_label3(String::new());
        self.set_progress(0.0);
    }

    fn minor_patch_progress(&self, downloaded: u64, total: u64) {
        if total > 0 {
            self.set_progress(downloaded as f32 / total as f32);
        }
        let speed = self.speed.lock().unwrap().tick(downloaded);
        let finished = total > 0 && downloaded >= total;
        // Update immediately on the final tick so the speed indicator is
        // dropped the moment the download completes; otherwise throttle.
        if finished || self.should_update_ui() {
            self.log(&format!(
                "[gui-debug] Reporter::minor_patch_progress({}/{})",
                downloaded, total
            ));
            let ctx = self.dl.lock().unwrap().clone();
            let speed_str = format_speed(speed);
            // Title row carries the live speed, mirroring the normal
            // "Installing update from X to Y (speed)" label; once finished
            // the speed is dropped.
            if finished {
                self.set_label2(tr("gui-patcher-minor-patch-title", &[&ctx.cur_ver]));
            } else {
                self.set_label2(tr(
                    "gui-patcher-minor-patch-title-speed",
                    &[&ctx.cur_ver, &speed_str],
                ));
            }
            self.set_label1(tr(
                "gui-patcher-minor-patch-progress",
                &[&progress::format_size(downloaded), &progress::format_size(total)],
            ));
            // ETA: remaining bytes / current speed.
            let remaining = total.saturating_sub(downloaded);
            let eta_secs = if speed > 0.0 { remaining as f64 / speed } else { 0.0 };
            let eta_text = if eta_secs > 1.0 {
                format_eta(eta_secs)
            } else {
                String::new()
            };
            self.set_label3(eta_text);
        }
    }

    fn extracting(&self, index: usize, count: usize) {
        self.log(&format!("[gui-debug] Reporter::extracting({}, {})", index, count));
        // Shown between download and apply; for a package that is a single huge
        // file the subsequent patch step reports no per-file progress until it
        // completes, so this label reassures the user work is ongoing.
        self.set_label3(String::new());
        self.set_label1(tr(
            "gui-patcher-extracting-package",
            &[&index.to_string(), &count.to_string()],
        ));
    }

    fn begin_verify(&self, total: usize) {
        self.log(&format!("[gui-debug] Reporter::begin_verify(total={})", total));
        // Pre-patch verification phase (DeadPatch checksum check): reset the
        // bar and switch the label away from the download state.  Per-file
        // labels then follow via verify_progress.
        self.set_label1(tr("gui-patcher-verifying-files", &[]));
        self.set_label3(String::new());
        self.set_progress(0.0);
    }

    fn verify_progress(&self, done: usize, total: usize, rel_path: &str) {
        if total > 0 {
            self.set_progress(done as f32 / total as f32);
        }
        // Update immediately on the first and last file so the bar/label move
        // away from the download state without waiting for the ~100ms throttle.
        if done == 1 || done == total || self.should_update_ui() {
            self.log(&format!("[gui-debug] Reporter::verify_progress({}/{}, {})", done, total, rel_path));
            self.set_label1(tr(
                "gui-patcher-verifying-file",
                &[&done.to_string(), &total.to_string(), rel_path],
            ));
        }
    }

    fn planning(&self) {
        self.log("[gui-debug] Reporter::planning()");
        // DeadPatch planning phase: show a status while the patch execution
        // plan is computed/emitted.  The bar is left as-is; begin_apply
        // resets it for the apply phase.
        self.set_label1(tr("gui-patcher-planning", &[]));
        self.set_label3(String::new());
    }

    fn begin_apply(&self, total_files: usize, total_bytes: u64) {
        self.log(&format!(
            "[gui-debug] Reporter::begin_apply(files={total_files}, bytes={total_bytes})"
        ));
        *self.apply_bytes_total.lock().unwrap() = total_bytes;
        // Requirement 6: reset the progress bar to 0 for the apply phase.
        self.set_label3(String::new());
        self.set_progress(0.0);
    }

    fn apply_bytes(&self, done: u64, total: u64) {
        if total > 0 {
            self.set_progress(done as f32 / total as f32);
        }
    }

    fn apply_progress(&self, done: usize, total: usize, rel_path: &str) {
        // Only drive the bar from the file count when the caller did not
        // announce a byte total (e.g. the CMS zip patcher); TMS reports the
        // byte progress separately so the bar tracks the real workload.
        if *self.apply_bytes_total.lock().unwrap() == 0 && total > 0 {
            self.set_progress(done as f32 / total as f32);
        }
        if self.should_update_ui() || done == total {
            self.log(&format!("[gui-debug] Reporter::apply_progress({}/{}, {})", done, total, rel_path));
            self.set_label1(tr(
                "gui-patcher-applying-update",
                &[&done.to_string(), &total.to_string(), rel_path],
            ));
        }
    }

    fn begin_repair(&self, _total: usize, total_bytes: u64) {
        self.log(&format!("[gui-debug] Reporter::begin_repair(total={}, bytes={})", _total, total_bytes));
        *self.repair_total_bytes.lock().unwrap() = total_bytes;
        *self.speed.lock().unwrap() = SpeedState::reset();
        self.set_label3(String::new());
        self.set_progress(0.0);
    }

    fn repair_progress(&self, done: usize, total: usize, rel_path: &str, downloaded: u64) {
        let total_bytes = *self.repair_total_bytes.lock().unwrap();
        if total_bytes > 0 {
            self.set_progress(downloaded as f32 / total_bytes as f32);
        } else if total > 0 {
            // Fallback: use file count when byte count is unavailable.
            self.set_progress(done as f32 / total as f32);
        }
        let speed = self.speed.lock().unwrap().tick(downloaded);
        if self.should_update_ui() || done == total {
            self.log(&format!("[gui-debug] Reporter::repair_progress({}/{}, {}, dl={})", done, total, rel_path, downloaded));
            self.set_label1(tr(
                "gui-patcher-repairing-file",
                &[&done.to_string(), &total.to_string(), rel_path, &format_speed(speed)],
            ));
        }
    }

    fn purging(&self) {
        self.log("[gui-debug] Reporter::purging()");
        self.set_label1(tr("gui-patcher-purge", &[]));
        self.set_label3(String::new());
        self.set_progress(0.0);
    }

    fn nxoverlay(&self) {
        self.log("[gui-debug] Reporter::nxoverlay()");
        self.set_label1(tr("gui-patcher-clear-nxoverlay-cache", &[]));
        self.set_label3(String::new());
    }

    fn finish(&self, msg: &str, close: bool) {
        self.log(&format!("[gui-debug] Reporter::finish(msg='{}', close={})", msg, close));
        self.set_label3(String::new());
        if !msg.is_empty() {
            self.set_label1(msg.to_string());
        }
        if close {
            if let Ok(mut m) = self.ui.lock() {
                m.should_close = true;
            }
        }
    }

    fn set_retry_available(&self, available: bool) {
        self.log(&format!("[gui-debug] Reporter::set_retry_available({available})"));
        if let Ok(mut m) = self.ui.lock() {
            m.retry_available = available;
            // Drop any request made in the brief window before the link is
            // hidden, so a stale click cannot trigger an extra launch.
            if !available {
                m.retry_requested = false;
            }
        }
    }

    fn take_retry_request(&self) -> bool {
        match self.ui.lock() {
            Ok(mut m) => std::mem::take(&mut m.retry_requested),
            Err(_) => false,
        }
    }

    fn set_launch_anyway_available(&self, available: bool) {
        self.log(&format!("[gui-debug] Reporter::set_launch_anyway_available({available})"));
        if let Ok(mut m) = self.ui.lock() {
            m.launch_anyway_available = available;
            // Drop a click made just before the link is hidden, so it cannot
            // trigger an extra launch.
            if !available {
                m.launch_anyway_requested = false;
            }
        }
    }

    fn take_launch_anyway_request(&self) -> bool {
        match self.ui.lock() {
            Ok(mut m) => std::mem::take(&mut m.launch_anyway_requested),
            Err(_) => false,
        }
    }
}

impl GuiReporter {
    /// Render the label1 "downloading" line for the current package + speed,
    /// and update the ETA label.
    fn render_download(&self, downloaded: u64) {
        let ctx = self.dl.lock().unwrap().clone();
        let speed = self.speed.lock().unwrap().tick(downloaded);
        let speed_str = format_speed(speed);
        let finished = ctx.total > 0 && downloaded >= ctx.total;
        if self.is_tms {
            self.set_label1(tr(
                "gui-patcher-downloading-update-tms",
                &[
                    &ctx.cur_ver,
                    &ctx.tgt_ver,
                    &progress::format_size(downloaded),
                    &progress::format_size(ctx.total),
                ],
            ));
        } else {
            self.set_label1(tr(
                "gui-patcher-downloading-update",
                &[&ctx.index.to_string(), &ctx.count.to_string(), &speed_str],
            ));
        }
        // Keep label2 updated with the live download speed while the download
        // runs; once it completes, drop the speed indicator entirely.
        if finished {
            self.set_label2(tr(
                "gui-patcher-installing-update-from-nospeed",
                &[&ctx.cur_ver, &ctx.tgt_ver],
            ));
        } else {
            self.set_label2(tr(
                "gui-patcher-installing-update-from",
                &[&ctx.cur_ver, &ctx.tgt_ver, &speed_str],
            ));
        }
        // ETA: remaining bytes / current speed.
        let remaining = ctx.total.saturating_sub(downloaded);
        let eta_secs = if speed > 0.0 { remaining as f64 / speed } else { 0.0 };
        let eta_text = if eta_secs > 1.0 {
            format_eta(eta_secs)
        } else {
            String::new()
        };
        self.set_label3(eta_text);
    }
}

/// Run the patch procedure with the GUI. Validates the client directory up
/// front (requirement 2: an invalid path shows no window and returns an error,
/// which propagates to a non-zero exit code). Otherwise shows the window and
/// patches on a background thread.
#[allow(clippy::too_many_arguments)]
pub fn run_gui_patch(
    target: &Path,
    version: &str,
    launch_after: bool,
    allow_insecure: bool,
    proxy: Option<&str>,
    purge_wz_files: bool,
    lrhook: bool,
    close_after_finishing: bool,
    keep_old_wz_files: bool,
    region: Region,
    maint_id: Option<u64>,
    use_backup: bool,
) -> Result<()> {
    // Validate the client directory before showing anything. (Done before
    // hiding the console so an invalid-path error is still visible when run
    // from a terminal.)
    let is_tms = region.is_tms();
    let data_dir = match region {
        Region::Cms => "mxd",
        Region::CmsCw => "mxdclassic",
        Region::Tms | Region::TmsQa => "Data",
        _ => "mxd",
    };
    if !target.join(data_dir).is_dir() {
        bail!(
            "no '{}' directory found in {}; not a {} client directory",
            data_dir,
            target.display(),
            region
        );
    }

    // Hide the empty console window when we own it (launched from Explorer /
    // a shortcut). Left untouched when launched from a real terminal.
    crate::gui::hide_own_console();

    let ui = UiModel::new();
    // Inform the GUI renderer which region we're patching for (used to
    // select the appropriate background image, etc.).
    {
        let region_str = match region {
            Region::Cms => "cms",
            Region::CmsCw => "cms_cw",
            Region::Tms | Region::TmsQa => "tms",
            _ => "",
        };
        if let Ok(mut m) = ui.lock() {
            m.region = region_str.to_string();
        }
    }
    let log_path = target.join("cmsdl_patcher.log");
    let reporter = Arc::new(GuiReporter::new(Arc::clone(&ui), log_path.clone(), is_tms));
    // Create the log file (and its session header) up front so the "View log"
    // link always has a valid target, even if no update is ever found.
    reporter.open_log();
    if let Ok(mut m) = ui.lock() {
        m.log_path = log_path.to_string_lossy().to_string();
    }
    progress::set_reporter(reporter.clone() as Arc<dyn Reporter>);
    reporter.log("[gui-debug] GuiReporter registered successfully");
    crate::plog!("[gui-debug] set_reporter called, is_tms={}", is_tms);

    // Show an advisory when patching on a mechanical hard disk.
    if crate::is_hdd::is_hdd(target) {
        reporter.log("warning: target drive is a mechanical hard disk (HDD); patching may be slower than on an SSD.");
        if let Ok(mut m) = ui.lock() {
            m.hdd_notice = tr("gui-is-hdd", &[]);
        }
    }

    // Fetch the most recent maintenance notice in the background.
    let ui_maint = Arc::clone(&ui);
    let agent_maint = crate::net::agent(allow_insecure, proxy);
    std::thread::spawn(move || {
        if let Some((title, body, date, estimated_end)) =
            maintenance::fetch_for_gui(&agent_maint, region, maint_id)
        {
            if let Ok(mut m) = ui_maint.lock() {
                m.maintenance_title = format!("{title} ({})", maintenance::fmt_gui_date(&date));
                m.maintenance_body = body;
                // Fold the notice once the estimated end time has passed.
                let now = chrono::Utc::now().timestamp();
                m.maintenance_folded = estimated_end.map(|end| now >= end).unwrap_or(false);
            }
        }
    });

    // Run the patch on a background thread so the message loop stays live.
    let target_buf = target.to_path_buf();
    let version_buf = version.to_string();
    let proxy_buf = proxy.map(|s| s.to_string());
    let ui_for_result = Arc::clone(&ui);
    // Set once the window has closed, so the background thread can stop
    // waiting for a launch retry.
    let window_closed = Arc::new(AtomicBool::new(false));
    let window_closed_thread = Arc::clone(&window_closed);
    std::thread::spawn(move || {
        crate::plog!("[gui-debug] background patch thread started");
        let proxy = proxy_buf.as_deref();
        let res = run_patch_flow(
            &target_buf, &version_buf, launch_after,
            allow_insecure, proxy, purge_wz_files, lrhook, close_after_finishing,
            keep_old_wz_files, region, &window_closed_thread, use_backup,
        );
        if let Err(e) = &res {
            crate::plog!("error: {e:#}");
            // Surface the failure on the status line; leave the window open.
            // The raw error is kept in the log above, and the label shows a
            // short localized message.
            progress::finish(&tr_error(e), false);
            // The patch server could not be reached, but the installed client
            // may still be playable, so offer to launch it as requested. TMS
            // patching does not launch the game.
            if launch_after && !region.is_tms() && is_network_connect_error(e) {
                offer_launch_anyway(&target_buf, region, lrhook, &window_closed_thread);
            }
        } else if let Ok(mut m) = ui_for_result.lock() {
            m.exit_code = 0;
        }
    });

    // Block on the window's message loop until it closes.
    let ui_hold = Arc::clone(&ui);
    gui::run_window(ui)?;
    window_closed.store(true, Ordering::SeqCst);

    let exit_code = ui_hold.lock().unwrap().exit_code;
    if exit_code != 0 {
        anyhow::bail!("patch failed (exit code {exit_code})");
    }
    Ok(())
}

/// The patch + optional launch flow, reporting through `progress::*`.
#[allow(clippy::too_many_arguments)]
fn run_patch_flow(
    target: &Path,
    version: &str,
    launch_after: bool,
    allow_insecure: bool,
    proxy: Option<&str>,
    purge_wz_files: bool,
    lrhook: bool,
    close_after_finishing: bool,
    keep_old_wz_files: bool,
    region: Region,
    window_closed: &AtomicBool,
    use_backup: bool,
) -> Result<()> {
    crate::plog!("[gui-debug] run_patch_flow entered, region={}", region);
    if region.is_tms() {
        crate::plog!("[gui-debug] entering TMS patch path");
        // TMS: use tms_patch. Progress reporting (scanning, installing,
        // download/apply/repair progress) is handled inside apply_patches.
        // We handle the final finish message here so that the background
        // thread can set exit_code=0 before the window closes.
        use crate::tms_patch::PatchOutcome as TmsPatchOutcome;
        let outcome = crate::tms_patch::apply_patches(
            target,
            version,
            allow_insecure,
            proxy,
            purge_wz_files,
            region.is_tms_qa(),
        )?;
        // A minor-patch executable hotfix counts as an update: it should end on
        // "Update complete" (and close with --close-after-finishing), not the
        // misleading "No update found".
        let done_key = match outcome {
            TmsPatchOutcome::Updated | TmsPatchOutcome::MinorPatchApplied => {
                "gui-patcher-patch-successful"
            }
            TmsPatchOutcome::AlreadyUpToDate => "gui-patcher-nopatch-successful",
        };
        // NxOverlay caches only change when WZ files are patched, so don't
        // advertise an overlay clear for a mere executable hotfix.
        let overlay_clear = matches!(outcome, TmsPatchOutcome::Updated);
        progress::finish(&finish_message(done_key, overlay_clear), close_after_finishing);
        return Ok(());
    }

    use crate::cms_patch::{apply_patches, PatchOutcome};

    let outcome = if region == Region::CmsCw {
        crate::cms::with_config(crate::cms_cw::CW_CONFIG, || {
            apply_patches(region, target, version, allow_insecure, proxy, purge_wz_files, keep_old_wz_files, use_backup)
        })?
    } else {
        apply_patches(region, target, version, allow_insecure, proxy, purge_wz_files, keep_old_wz_files, use_backup)?
    };

    // Choose the terminal label based on whether an update was applied and
    // whether we were asked to launch the game (requirements 9 and 10).
    let updated = outcome == PatchOutcome::Updated;
    let (done_key, launch_key) = match outcome {
        PatchOutcome::Updated => {
            ("gui-patcher-patch-successful", "gui-patcher-patch-successful-launch")
        }
        PatchOutcome::AlreadyUpToDate => {
            ("gui-patcher-nopatch-successful", "gui-patcher-nopatch-successful-launch")
        }
    };

    if launch_after {
        // A Windows update is already staged or installed and waiting to finish
        // (usually a restart owed), so hold here instead of launching: starting
        // the game now would only be cut short by the pending restart. label1
        // doubles as a clickable link that opens the Windows Update page, and
        // the window stays open so the user can retry afterwards.
        if crate::win_update::pending_updates() {
            crate::plog!("pending Windows update; holding before launch.");
            progress::finish(&tr("gui-patcher-pending-windows-update", &[]), false);
            progress::set_retry_available(true);
            while !window_closed.load(Ordering::SeqCst) {
                if progress::take_retry_request() {
                    crate::plog!("pending Windows Update link clicked; opening its settings page.");
                    if let Err(e) = crate::win_update::open_settings() {
                        crate::plog!("warning: could not open the Windows Update settings page: {e:#}");
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            return Ok(());
        }

        // Attempt the (UAC-elevated) launch for this region.
        let try_launch = || launch_game(target, region, lrhook);

        // Show the "launching" message, then attempt the launch.
        progress::finish(&finish_message(launch_key, updated), false);
        match try_launch() {
            Ok(()) => {
                crate::plog!("launch requested; closing patcher.");
                progress::finish("", true); // close the window
            }
            Err(e) => {
                // Keep the window open on a launch failure so the error stays
                // visible, even when --close-after-finishing was requested, and
                // turn the status line into a clickable retry link.
                crate::plog!("launch failed or was declined: {e:#}");
                progress::finish(&tr("gui-patcher-launch-fail", &[]), false);
                progress::set_retry_available(true);
                // Wait until the user retries (or closes the window). Retrying
                // only re-spawns the game process, so repeating it is safe.
                while !window_closed.load(Ordering::SeqCst) {
                    if progress::take_retry_request() {
                        crate::plog!("launch retry requested.");
                        progress::set_retry_available(false);
                        progress::finish(&finish_message(launch_key, updated), false);
                        match try_launch() {
                            Ok(()) => {
                                crate::plog!("launch requested; closing patcher.");
                                progress::finish("", true);
                                break;
                            }
                            Err(e) => {
                                crate::plog!("launch failed or was declined: {e:#}");
                                progress::finish(&tr("gui-patcher-launch-fail", &[]), false);
                                progress::set_retry_available(true);
                            }
                        }
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
            }
        }
    } else {
        // Show the final status; close automatically when requested.
        progress::finish(&finish_message(done_key, updated), close_after_finishing);
    }

    Ok(())
}

/// Launch the client for `region` with `--sqLauncher` (through rslocalehook
/// for CMS when `lrhook` is set and installed). The client's manifest makes
/// Windows ask for elevation.
fn launch_game(target: &Path, region: Region, lrhook: bool) -> Result<()> {
    match region {
        Region::Cms => crate::cms_patch::launch_client(target, lrhook),
        Region::CmsCw => crate::cms_cw::launch_client(target),
        _ => crate::cms_patch::launch_client(target, lrhook),
    }
}

/// Offer the "Try to launch anyway" link after the patch server could not be
/// reached while `--launch-after-patching` was requested, and launch the
/// installed client when the link is clicked.
///
/// The connect error stays on label1 until the click. A failed or declined
/// launch then turns label1 into the usual "click to retry" link. Returns once
/// a launch succeeds (closing the window) or the window is closed.
fn offer_launch_anyway(target: &Path, region: Region, lrhook: bool, window_closed: &AtomicBool) {
    progress::set_launch_anyway_available(true);
    while !window_closed.load(Ordering::SeqCst) {
        if progress::take_launch_anyway_request() || progress::take_retry_request() {
            crate::plog!("launching the installed client without updating.");
            progress::set_launch_anyway_available(false);
            progress::set_retry_available(false);
            progress::finish(&tr("gui-patcher-launching", &[]), false);
            match launch_game(target, region, lrhook) {
                Ok(()) => {
                    crate::plog!("launch requested; closing patcher.");
                    progress::finish("", true);
                    return;
                }
                Err(e) => {
                    crate::plog!("launch failed or was declined: {e:#}");
                    progress::finish(&tr("gui-patcher-launch-fail", &[]), false);
                    progress::set_retry_available(true);
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// Compose the terminal status message for the GUI patcher.
///
/// When a patch was actually applied, the NxOverlay overlay caches are
/// cleared (best-effort) and a localized note about it is appended so the
/// cleanup step is visible on the final screen.
fn finish_message(done_key: &str, updated: bool) -> String {
    if updated && crate::nxoverlay::clear_nxoverlay() {
        format!(
            "{} · {}",
            tr(done_key, &[]),
            tr("gui-patcher-nxoverlay-cleared", &[])
        )
    } else {
        tr(done_key, &[])
    }
}
