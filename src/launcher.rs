//! Detection of a running official game launcher.
//!
//! The official CN V3 launcher (`MxdLauncher.exe`) keeps files inside its
//! installation directory mapped while it runs, so downloading, patching or
//! removing the client from that directory fails while it is open.  The NSIS
//! installers use the undocumented `is_launcher_running` probe (see
//! `main.rs`) to ask the user to close it first.
//!
//! On non-Windows targets the probe always reports `false`.

use std::path::Path;

/// Executable name of the official (V3) launcher.
pub(crate) const OFFICIAL_LAUNCHER_EXE: &str = "MxdLauncher.exe";

/// Returns `true` when the official launcher from `dir` is currently running.
///
/// A running `MxdLauncher.exe` whose executable path cannot be queried (for
/// example because it runs elevated) is treated as running, so the user is
/// asked to close it instead of the operation failing on locked files.
pub fn is_official_launcher_running(dir: &Path) -> bool {
    #[cfg(windows)]
    {
        imp::is_running(dir, OFFICIAL_LAUNCHER_EXE)
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
        false
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::OsString;
    use std::mem;
    use std::os::windows::ffi::OsStringExt;
    use std::path::{Path, PathBuf};

    // ── Raw FFI: kernel32.dll ─────────────────────────────────────────────

    #[repr(C)]
    struct ProcessEntry32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; 260],
    }

    extern "system" {
        fn CreateToolhelp32Snapshot(dwFlags: u32, th32ProcessID: u32) -> isize;
        fn Process32FirstW(hSnapshot: isize, lppe: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(hSnapshot: isize, lppe: *mut ProcessEntry32W) -> i32;
        fn OpenProcess(dwDesiredAccess: u32, bInheritHandle: i32, dwProcessId: u32) -> isize;
        fn QueryFullProcessImageNameW(
            hProcess: isize,
            dwFlags: u32,
            lpExeName: *mut u16,
            lpdwSize: *mut u32,
        ) -> i32;
        fn CloseHandle(hObject: isize) -> i32;
    }

    const INVALID_HANDLE_VALUE: isize = -1;
    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

    pub(super) fn is_running(dir: &Path, exe_name: &str) -> bool {
        // Nothing to close when the launcher is not even installed here.
        if !dir.join(exe_name).exists() {
            return false;
        }
        let target = normalize(dir);

        // SAFETY: the snapshot handle and every entry buffer are owned by this
        // function; all pointers passed out point to initialized storage.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return false;
            }

            let mut entry: ProcessEntry32W = mem::zeroed();
            entry.dw_size = mem::size_of::<ProcessEntry32W>() as u32;

            let mut found = false;
            let mut has_entry = Process32FirstW(snapshot, &mut entry) != 0;
            while has_entry {
                if exe_name_matches(&entry.sz_exe_file, exe_name) {
                    match process_dir(entry.th32_process_id) {
                        Some(parent) if normalize(&parent) == target => {
                            found = true;
                            break;
                        }
                        // Path unavailable (e.g. elevated process): assume it is
                        // the launcher we care about.
                        None => {
                            found = true;
                            break;
                        }
                        Some(_) => {}
                    }
                }
                has_entry = Process32NextW(snapshot, &mut entry) != 0;
            }

            CloseHandle(snapshot);
            found
        }
    }

    /// Directory holding the executable of `pid`, or `None` when the path
    /// cannot be queried (e.g. access denied).
    unsafe fn process_dir(pid: u32) -> Option<PathBuf> {
        if pid == 0 {
            return None;
        }
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle == 0 {
            return None;
        }
        let mut buf = vec![0u16; 32 * 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len) != 0;
        CloseHandle(handle);
        if !ok {
            return None;
        }
        let path = PathBuf::from(OsString::from_wide(&buf[..len as usize]));
        path.parent().map(Path::to_path_buf)
    }

    /// Case-insensitive comparison of a NUL-terminated `szExeFile` buffer with
    /// the expected executable name.
    fn exe_name_matches(entry: &[u16], name: &str) -> bool {
        let len = entry.iter().position(|&c| c == 0).unwrap_or(entry.len());
        String::from_utf16_lossy(&entry[..len]).eq_ignore_ascii_case(name)
    }

    /// Canonicalize a directory when possible and normalize it for comparison:
    /// verbatim prefix removed, forward slashes converted, trailing separators
    /// trimmed and the whole string lowercased (Windows paths are
    /// case-insensitive).
    fn normalize(path: &Path) -> String {
        let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let text = canonical.to_string_lossy().replace('/', "\\");
        let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
        text.trim_end_matches('\\').to_lowercase()
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::os::windows::ffi::OsStrExt;

        fn wide(text: &str) -> Vec<u16> {
            let mut buf: Vec<u16> = std::ffi::OsStr::new(text).encode_wide().collect();
            buf.push(0);
            buf.resize(260, 0);
            buf
        }

        #[test]
        fn matches_executable_name_ignoring_case() {
            assert!(exe_name_matches(&wide("MxdLauncher.exe"), "MxdLauncher.exe"));
            assert!(exe_name_matches(&wide("mxdlauncher.EXE"), "MxdLauncher.exe"));
            assert!(!exe_name_matches(&wide("MapleStory.exe"), "MxdLauncher.exe"));
            assert!(!exe_name_matches(&wide(""), "MxdLauncher.exe"));
        }

        #[test]
        fn normalizes_equivalent_directory_spellings() {
            let dir = std::env::temp_dir();
            let with_separator = PathBuf::from(format!("{}\\", dir.display()));
            assert_eq!(normalize(&dir), normalize(&with_separator));
        }
    }
}
