# cmsdl
[简体中文](https://github.com/HikariCalyx/cmsdl/tree/main/README.zh-CN.md)
[繁體中文](https://github.com/HikariCalyx/cmsdl/tree/main/README.zh-TW.md)

> CMSDL is now considered feature complete. No further feature updates shall be provided unless a breaking change is discovered.

A downloader designed for Greater China region mushroom game.

*This project is not officially supported or endorsed by SQ Games and Black Orange Games*

## Why create this?
I don't want to use the bloated launcher developed by SQ Games at all.
This program is meant for a full replacement of CMS official v3 Launcher.

For chat records about how it was developed, see chat_records directory.

## Can I integrate CMSDL to my own project?
Yes of course, as long as it's not used for cheating in game.

## Will I get banned by operator because of this program?
No. This program is built with minimum previlege requirements in mind, and it does not require elevation at all. When you launch game with cmsdl, cmsdl will close itself after game is launched. Besides, anti-tampering is implemented in all regions of mushroom games since 2023: The server will refuse you from logging into the game if game data are corrupted or modified.

Feel free to review the source code. If you still have concerns, then don't use it.

Gaming hackers are unwelcome.

## Usage
### CMS
- Get latest CMS client:
```bash
~/cmsdl cms --check
```

- Download, or integrity check, or repair CMS client
```bash
~/cmsdl cms --download /path/to/cms/client
```
If the download was interrupted, you can rerun and it will continue to download.

- Download only files containing "_Canvas", "String", or "Reactor" in any path to /path/to/cms/client:
```bash
./cmsdl cms --download /path/to/cms/client --filter="_Canvas:String:Reactor"
```

- Download only files not containing "_Canvas", "String", or "Reactor" in any path to /path/to/cms/client:
```bash
./cmsdl cms --download /path/to/cms/client --filter="_Canvas:String:Reactor" --invert-filter
```

- Download only files ending in ".wz" and files starting with "Maple" in any path to /path/to/cms/client:
```bash
./cmsdl cms --download /path/to/cms/client --filter-regex=".wz$":"^Maple"
```

- Download only files from all paths that do not end with .wz and do not start with "Maple" to /path/to/cms/client:
```bash
./cmsdl cms --download /path/to/cms/client --filter-regex=".wz$":"^Maple" --invert-filter
```

- List all available CMS patches
```bash
./cmsdl cms --patch list
```

- Patch CMS client to latest version (including minor patches), and/or launch the game after patching:
```bash
./cmsdl cms --patch latest /path/to/cms/client [--launch-after-patching]
```

- Create launch shortcut (Windows only)：
```bash
./cmsdl cms --create-shortcut /path/to/cms/client
```

### CMS Classic World (cms_cw)
`cms_cw` (MapleStory Classic World CN / 冒险岛怀旧服) supports the same commands as `cms`:
```bash
./cmsdl cms_cw --check
./cmsdl cms_cw --download /path/to/cms_cw/client
./cmsdl cms_cw --patch latest /path/to/cms_cw/client
./cmsdl cms_cw --create-shortcut /path/to/cms_cw/client
```

Any command that lists a region also accepts `cms_cw` instead of `cms`, including `--upgrade-path-check` below.

### TMS
- `tms_qa` uses the same commands and behavior as `tms`, but fetches the QA
  manifest from `productInfo_qa.json`.

- `--patch latest` and `--upgrade-path-check latest` resolve `latest` against
  both manifests. A pre-release build published only in the QA manifest becomes
  the target, and the full client size comes from that manifest. When the patch
  server has no patch reaching it yet, the command stops with "no applicable
  patch" instead of patching to an older version.

- Get latest TMS client:
```bash
./cmsdl tms --check
```

- Download, or checksum check, or repair TMS client:
```bash
./cmsdl tms --download /path/to/tms/client
```

The client executable is kept current: when `MapleStory.exe` is missing, or is still the pristine copy listed in the manifest, the standalone executable hotfix (`ExePatch.dat`) published for the installed version is downloaded and installed instead. An executable that a previous hotfix already replaced is left untouched.

- Download only files containing "_Canvas", "String", or "Reactor" in any path to /path/to/tms/client:
```bash
./cmsdl tms --download /path/to/tms/client --filter="_Canvas:String:Reactor"
```

- Download only files not containing "_Canvas", "String", or "Reactor" in any path to /path/to/tms/client:
```bash
./cmsdl tms --download /path/to/tms/client --filter="_Canvas:String:Reactor" --invert-filter
```

- Download only files ending in ".wz" and files starting with "Maple" in any path to /path/to/tms/client:
```bash
./cmsdl tms --download /path/to/tms/client --filter-regex=".wz$":"^Maple"
```

- Download only files from all paths that do not end with .wz and do not start with "Maple" to /path/to/tms/client:
```bash
./cmsdl tms --download /path/to/tms/client --filter-regex=".wz$":"^Maple" --invert-filter
```

- Patch TMS client to latest version, as well as minor patches:
```bash
./cmsdl tms --patch latest /path/to/tms/client
```

An interrupted patch download (including the large incremental patch files) resumes from where it stopped the next time the patch runs, instead of starting over. If the patch was already downloaded and decompressed, an interrupted apply reuses it without fetching the patch again.

### Save a manifest
Save the region's manifest file, for example for inspection or offline use:
```bash
./cmsdl cms --save-manifest /path/to/client_all_files_list.dat --build 1210
./cmsdl cms_cw --save-manifest /path/to/cms_cw/manifest
./cmsdl tms --save-manifest /path/to/productInfo.json
./cmsdl tms_qa --save-manifest /path/to/tms_qa/manifest
```

For `cms`/`cms_cw` the saved file is `client_all_files_list.dat`; `--build` selects the build (the latest build is used when it is omitted). For `tms`/`tms_qa` the saved file is `productInfo.json`. When the path is an existing directory (or ends with a path separator) the file is written inside it under its own name. Any existing destination file is overwritten.

For `cms`/`cms_cw`, `--build-since <NUMBER>` saves one manifest per available build from that build to the latest, each under its own directory:
```bash
./cmsdl cms --save-manifest /path/to/manifests --build-since 900
# /path/to/manifests/900/client_all_files_list.dat
# /path/to/manifests/920/client_all_files_list.dat
# ...
```
Builds that do not exist on the server are skipped. `--build` cannot be combined with `--build-since` in this mode.

### Generate a manifest
Rebuild `client_all_files_list.dat` from an installed client, for example when the original manifest was deleted:
```bash
./cmsdl cms --generate-manifest /path/to/cms/client --build 1210 -o client_all_files_list.dat
./cmsdl cms_cw --generate-manifest /path/to/cms_cw/client --build 1266 -o manifest.dat
```

The client directory is the positional argument and `-o/--output` is required. `--build <NUMBER>` is required because the build number only exists in the manifest header, so pass the build the client was downloaded from. The version is read from the client's `LocalVersion3.xml`. Every file under the region's data directory (`mxd` for CMS, `mxdclassic` for CMS CW) is listed with its size and MD5; the patcher's `DataBk` backup and `.incomplete` sidecars are skipped. When `-o` is an existing directory (or ends with a path separator), `client_all_files_list.dat` is written inside it. Any existing destination file is overwritten.

### Download from the backup manifest
If the official manifest endpoint is unavailable (or a build is no longer listed), use the mirrored manifests with `--use-backup`:
```bash
./cmsdl cms --download /path/to/cms/client --use-backup
./cmsdl cms --download /path/to/cms/client --use-backup --build 1256
./cmsdl tms --download /path/to/tms/client --use-backup --build 284
```

The manifest is mirrored in `HikariCalyx/cmsdl_manifest` on GitHub and Gitee. Contents are read from the GitHub raw files (`https://raw.githubusercontent.com/HikariCalyx/cmsdl_manifest/main/manifests/<region>/<build>/`, `client_all_files_list.dat` for `cms`/`cms_cw` and `productInfo.json` for `tms`/`tms_qa`), falling back to Gitee (`https://gitee.com/HikariCalyx/cmsdl_manifest/raw/main/manifests/...`). The available builds are the union of both repositories' API listings. When `--build` is omitted (or `default`), the newest mirrored build is used. Set `GITHUB_TOKEN`/`GH_TOKEN` and/or `GITEE_TOKEN` to raise the API rate limits. Only the manifest comes from the mirrors; client files are downloaded from the URLs recorded in it.

`--check --use-backup` queries the mirror without downloading:
```bash
./cmsdl cms --check --use-backup                      # newest mirrored build
./cmsdl cms --check --use-backup --build 1210         # a specific mirrored build
./cmsdl cms --check --use-backup --build-since 1200   # list mirrored builds from 1200
./cmsdl tms --check --use-backup --json
```

The same fallback applies without `--use-backup`: if `--check --build <NUMBER>` names a build the origin server no longer serves (for example a hidden build such as 1256), cmsdl reads that build from the backup mirrors automatically and marks the result `(backup)`. When the origin server cannot be queried at all and no `--build` is given, the newest mirrored build is used instead.

`--check --build-since` queries the origin server and the mirrors at the same time and lists their union. Builds that only exist on the mirrors (for example a hidden build) are shown with `(backup)` in the `LAST-MODIFIED` column; the JSON form keeps the usual schema and reports `"last_modified": null` for them. With `--json`, warnings and other diagnostics are not written to stderr at all:
```bash
./cmsdl cms --check --build-since 1200
```

`--download` behaves the same way: when the origin server cannot serve the requested build (or the TMS manifest cannot be fetched), the client is downloaded using the backup manifest. If neither the origin nor the mirrors can provide the build, the target directory is left without an `.incomplete` marker.

Patching never uses the mirrors unless asked to. With `--patch --use-backup` (cms/cms_cw), files that could not be patched are repaired from the mirrored manifest **whose version matches the patch target**, instead of the origin server's newest full index (which may be an older build, e.g. 1210 while the target is 0.0.0.39/1256):
```bash
./cmsdl cms --patch latest /path/to/cms/client --use-backup
```
Because the manifest is matched by version, this also repairs an explicit target (e.g. `--patch 0.0.0.39`), and `--purge-wz-files` uses the same manifest so newer files are not treated as stray. If no mirrored build publishes the target version, patching fails with that error instead of mixing versions. Without the flag the previous behavior is unchanged.

When repair has to fetch the originals of a specific version, the launcher's **default build** is checked as well: if no build in the live client list publishes that version (for example a build hidden from the origin server), the build named by the launcher's initial client list is used when its manifest header carries the version.

### Upgrade path check
Before patching, check whether the incremental patches needed to reach a version are actually smaller than downloading the full client for that version:
```bash
./cmsdl cms --upgrade-path-check latest /path/to/cms/client
./cmsdl cms_cw --upgrade-path-check latest /path/to/cms_cw/client
./cmsdl tms --upgrade-path-check latest /path/to/tms/client
```

The first argument is either a target version (e.g. `0.0.0.22` for CMS/CMS_CW, `281` for TMS) or `latest`. The installed client version is read from the client directory (`LocalVersion3.xml`, falling back to `Base.wz` for CMS; `Data/Base/Base.wz` for TMS).

Add `--verbose` (or `-v`) to also list every patch that would be applied and the size of each patch file.

When the upgrade path is not larger than the full client, the recommended `--patch` command is printed:
```
current version: 278
target version:  282
patches needed:  2 (9.19 GiB)
full client:     version V282 (67.74 GiB)
you may apply the patch with cmsdl.exe tms --patch 282 B:\tms_upgtest
```

Exit codes:

| Code | Meaning |
| ---- | ------- |
| 0 | The patches are the same size as, or smaller than, the full client. |
| 1 | No applicable patch can be found. |
| 2 | The required patches are larger than the full client; re-downloading is recommended. |
| 3 | The current client version cannot be read. |
| 4 | The requested target version is older than the installed client. |
| 100 | The patch server cannot be accessed (after retrying). |

Notes:
- CMS/CMS_CW compare against the full client whose version matches the target. If that full client is not published yet, the most recent published client is used instead (shown as a fallback).
- TMS only publishes the latest full-client manifest, so an explicit target version skips the full-client comparison. With `latest`, if the newest full client has no patch yet, the check falls back to the last version actually reachable through the patch server.
- For TMS, the standalone executable hotfix (`ExePatch.dat`) for the latest version is always included in the patch total — the patcher applies it after reaching the latest version, whether the client was already up to date or was just upgraded to it.
- The Windows installers run this check automatically before updating (GUI mode) and offer to reinstall the full client when no patch is applicable or when patching would be larger than the client itself.

### Extra Tips
If you'd like to ensure cmsdl runs under a "Game Accelerator", please rename the program to MapleStory.exe, so the "Game Accelerator" could capture the program, and download stuff.

When you get SSL related error, you may want to add `--allow-insecure` switch. This is not recommended.

If you'd like to download via proxy, you can add switch `--proxy`, so it will download via system proxy, or your preferred proxy server like `socks5://127.0.0.1:9000` - depends on the proxy app you're using.

## How can I launch the game without bloated launcher if I already downloaded client before v0.1.4 release?
Pass `--sqLauncher` switch to MapleStory.exe, so the game will run.

Alternately, you can add this in shortcut properties.

## Building
### Windows
1. Download and install Visual Studio Build Tools and Git.
- https://aka.ms/vs/stable/vs_BuildTools.exe
- https://git-scm.com/install/windows

2. Install Rust by downloading rustup-init.exe from Rust website.
- https://rust-lang.org/learn/get-started/

3. Clone this repository.
```pwsh
git clone https://github.com/HikariCalyx/cmsdl
cd cmsdl
```

4. Build it.
```pwsh
cargo build --release
```

5. Optional: You can compress the binary with [UPX](https://github.com/upx/upx/releases) for much smaller size.
```
cd target\release
upx cmsdl.exe
```

### Linux
1. We assume you're using Debian-based distro, like Ubuntu. Please install necessary build tools:
```bash
sudo apt update
sudo apt install build-essential curl git
```

2. Install Rust.
```
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

3. Clone this repository.
```bash
git clone https://github.com/HikariCalyx/cmsdl
cd cmsdl
```

4. Build it.
```bash
cargo build --release
```

### macOS
1. Install Xcode commandline tools.
```bash
xcode-select --install
```

2. Install Rust.
```
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

3. Clone this repository.
```bash
git clone https://github.com/HikariCalyx/cmsdl
cd cmsdl
```

4. Build it.
```bash
cargo build --release
```

## Credits
- @Deneo , for reverse-enginerring job
- @InWILL for Locale Remulator
- [rslocalehook](https://github.com/HikariCalyx/rslocalehook), a Rust port of Locale Remulator used to run the client under a Simplified Chinese locale
- [choyang](https://x.com/choyang___) & [shio_rice](https://x.com/shio_rice0) for splash screen
- GUI part used [Maplestory OTF fonttype](https://maplestory.nexon.com/Media/Font)