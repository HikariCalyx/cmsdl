# cmsdl

> CMSDL 现已视为功能开发完成。除非发现破坏性变更，否则将不再提供新的功能更新。

一款为大中华区蘑菇游戏设计的下载器。

*本项目未获得SQ Games和Black Orange Games的官方支持或认可*

## 为什么要开发这个？
我完全不想用SQ Games官方开发的臃肿启动器。开发的主要目标是作为官方启动器的完全替代品。

如需了解它的开发过程，请查看 chat_records 目录。

## 我能否将CMSDL整合进我的项目？
只要不是用于游戏作弊，我们欢迎您将 CMSDL 整合进您的项目。

## 我会因为使用它而被运营商封号吗？

不会。本程序的设计权限要求极低，完全不需要提升权限。使用 cmsdl 启动游戏后，cmsdl 会在游戏启动后自动关闭。此外，自 2023 年起，所有地区的蘑菇游戏都已实装防篡改机制：如果游戏数据损坏或被修改，服务器将拒绝您登录游戏。

欢迎查看源代码。如果您仍对安全性有疑虑，那就不要使用。

我们不欢迎外挂玩家。

## 使用方法
### 国服 (冒险岛 Online)
- 检查最新的CMS客户端：
```bash
./cmsdl cms --check
```

- 下载/修复/检查CMS客户端：
```bash
./cmsdl cms --download /path/to/cms/client
```

如果下载中断，重新开启时会从中断的地方继续。

- 只下载所有路径中包含_Canvas，String，Reactor的文件到 /path/to/cms/client：
```bash
./cmsdl cms --download /path/to/cms/client --filter="_Canvas:String:Reactor"
```

- 只下载所有路径中不包含_Canvas，String，Reactor的文件到 /path/to/cms/client：
```bash
./cmsdl cms --download /path/to/cms/client --filter="_Canvas:String:Reactor" --invert-filter
```

- 只下载所有路径中所有以 .wz 结尾的文件，以及 Maple 开头的文件到 /path/to/cms/client：
```bash
./cmsdl cms --download /path/to/cms/client --filter-regex=".wz$":"^Maple"
```

- 只下载所有路径中所有不以 .wz 结尾的文件，且不以 Maple 开头的文件到 /path/to/cms/client：
```bash
./cmsdl cms --download /path/to/cms/client --filter-regex=".wz$":"^Maple" --invert-filter
```

- 查看已有的补丁文件
```bash
./cmsdl cms --patch list
```

- 更新CMS客户端到最新版本（包括minor patch），如果需要，请在更新完成后启动客户端：
```bash
./cmsdl cms --patch latest /path/to/cms/client [--launch-after-patching]
```

- 创建启动快捷方式（仅限 Windows）：
```bash
./cmsdl cms --create-shortcut /path/to/cms/client
```


### 国服怀旧服 (cms_cw)
`cms_cw`（冒险岛怀旧服 / MapleStory Classic World CN）支持与 `cms` 相同的命令：
```bash
./cmsdl cms_cw --check
./cmsdl cms_cw --download /path/to/cms_cw/client
./cmsdl cms_cw --patch latest /path/to/cms_cw/client
./cmsdl cms_cw --create-shortcut /path/to/cms_cw/client
```

任何需要指定大区的命令都可以用 `cms_cw` 替代 `cms`，包括下方的升级路径检查。

### 台服 (新枫之谷)
- `tms_qa` 与 `tms` 使用相同的命令和行为，但会从 `productInfo_qa.json` 获取 QA 清单。

- `--patch latest` 与 `--upgrade-path-check latest` 会同时参考生产清单与 QA 清单来解析 `latest`：仅出现在 QA 清单中的预发布版本会作为目标版本，完整客户端大小也取自该清单。若补丁服务器尚未发布可到达该版本的补丁，命令会以“no applicable patch”停止，而不会退回旧版本。

- 检查最新的TMS客户端：
```bash
./cmsdl tms --check
```

- 下载/修复/检查TMS客户端：
```bash
./cmsdl tms --download /path/to/tms/client
```

客户端主程序会保持最新：当 `MapleStory.exe` 缺失，或仍是清单中列出的原始版本时，会改为下载并安装当前版本对应的独立主程序热修复（`ExePatch.dat`）；已被热修复替换过的主程序不会被再次覆盖。

补丁下载（包括体积较大的增量补丁）如果中断，下次运行打补丁时会从中断处继续，而不会从头重新下载。如果补丁已经下载并解压，即使应用过程被中断，下次也会直接复用已解压的补丁，不再重新下载。

- 只下载所有路径中包含_Canvas，String，Reactor的文件到 /path/to/tms/client：
```bash
./cmsdl tms --download /path/to/tms/client --filter="_Canvas:String:Reactor"
```

- 只下载所有路径中不包含_Canvas，String，Reactor的文件到 /path/to/tms/client：
```bash
./cmsdl tms --download /path/to/tms/client --filter="_Canvas:String:Reactor" --invert-filter
```

- 只下载所有路径中所有以 .wz 结尾的文件，以及 Maple 开头的文件到 /path/to/tms/client：
```bash
./cmsdl tms --download /path/to/tms/client --filter-regex=".wz$":"^Maple"
```

- 只下载所有路径中所有不以 .wz 结尾的文件，且不以 Maple 开头的文件到 /path/to/tms/client：
```bash
./cmsdl tms --download /path/to/tms/client --filter-regex=".wz$":"^Maple" --invert-filter
```

### 保存清单文件
保存对应大区的清单文件，方便查看或在离线环境中使用：
```bash
./cmsdl cms --save-manifest /path/to/client_all_files_list.dat --build 1210
./cmsdl cms_cw --save-manifest /path/to/cms_cw/manifest
./cmsdl tms --save-manifest /path/to/productInfo.json
./cmsdl tms_qa --save-manifest /path/to/tms_qa/manifest
```

`cms`/`cms_cw` 保存的是 `client_all_files_list.dat`，可用 `--build` 指定版本（省略时使用最新版本）；`tms`/`tms_qa` 保存的是 `productInfo.json`。当路径是已存在的目录（或以路径分隔符结尾）时，文件会以其原始文件名保存到该目录中。目标位置已有的同名文件会被直接覆盖。

对于 `cms`/`cms_cw`，使用 `--build-since <NUMBER>` 会从该版本一直保存到最新版本，每个版本各占一个子目录：
```bash
./cmsdl cms --save-manifest /path/to/manifests --build-since 900
# /path/to/manifests/900/client_all_files_list.dat
# /path/to/manifests/920/client_all_files_list.dat
# ...
```
服务器上不存在的版本会被跳过。此模式下不能同时使用 `--build`。

### 重新生成清单文件
从已安装的客户端重新生成 `client_all_files_list.dat`，例如清单文件被删除后需要恢复时：
```bash
./cmsdl cms --generate-manifest /path/to/cms/client --build 1210 -o client_all_files_list.dat
./cmsdl cms_cw --generate-manifest /path/to/cms_cw/client --build 1266 -o manifest.dat
```

客户端目录作为位置参数，`-o/--output` 为必填项。`--build <NUMBER>` 也是必填项，因为版本号只存在于清单文件头中，请填写该客户端下载时对应的版本。版本字符串从客户端的 `LocalVersion3.xml` 读取。对应大区数据目录（CMS 为 `mxd`，CMS CW 为 `mxdclassic`）下的每个文件都会写入其大小与 MD5；补丁程序的 `DataBk` 备份目录与 `.incomplete` 标记文件会被跳过。当 `-o` 是已存在的目录（或以路径分隔符结尾）时，`client_all_files_list.dat` 会写入该目录中。目标位置已有的同名文件会被直接覆盖。

### 从备份清单文件下载
如果官方清单接口不可用（或某个版本已从官方清单中下架），可以配合 `--use-backup` 使用镜像的清单文件：
```bash
./cmsdl cms --download /path/to/cms/client --use-backup
./cmsdl cms --download /path/to/cms/client --use-backup --build 1256
./cmsdl tms --download /path/to/tms/client --use-backup --build 284
```

清单文件同时镜像在 GitHub 和 Gitee 的 `HikariCalyx/cmsdl_manifest` 仓库中。内容优先从 GitHub raw 地址读取（`https://raw.githubusercontent.com/HikariCalyx/cmsdl_manifest/main/manifests/<region>/<build>/`，`cms`/`cms_cw` 为 `client_all_files_list.dat`，`tms`/`tms_qa` 为 `productInfo.json`），失败时回退到 Gitee（`https://gitee.com/HikariCalyx/cmsdl_manifest/raw/main/manifests/...`）。可用版本为两个仓库 API 查询结果的并集。省略 `--build`（或使用 `default`）时会使用镜像中的最新版本。设置 `GITHUB_TOKEN`/`GH_TOKEN` 和/或 `GITEE_TOKEN` 可以提高 API 速率限制。只有清单文件来自镜像，客户端文件仍按清单中记录的地址下载。

`--check --use-backup` 可以在不下载的情况下查询镜像：
```bash
./cmsdl cms --check --use-backup                      # 镜像中的最新版本
./cmsdl cms --check --use-backup --build 1210         # 指定的镜像版本
./cmsdl cms --check --use-backup --build-since 1200   # 列出从 1200 开始的镜像版本
./cmsdl tms --check --use-backup --json
```

不使用 `--use-backup` 时也会自动回退：如果 `--check --build <NUMBER>` 指定的版本已不再由官方服务器提供（例如已隐藏的 1256），cmsdl 会自动从备份镜像读取该版本，并在结果中标记 `(backup)`。如果完全无法查询官方服务器且未指定 `--build`，则使用镜像中的最新版本。

`--check --build-since` 会同时查询官方服务器与备份镜像并列出两者的并集。仅存在于镜像中的版本（例如已隐藏的版本）会在 `LAST-MODIFIED` 列显示 `(backup)`；JSON 输出保持原有结构，对这些版本输出 `"last_modified": null`。使用 `--json` 时不会再向 stderr 输出警告等诊断信息：
```bash
./cmsdl cms --check --build-since 1200
```

`--download` 同样会回退：当官方服务器无法提供指定版本（或无法获取 TMS 清单）时，会使用备份清单下载客户端。如果官方和镜像都无法提供该版本，目标目录不会留下 `.incomplete` 标记。

打补丁时不会自动使用镜像，只有显式指定 `--patch --use-backup`（cms/cms_cw）才会：无法打补丁的文件将改为从**版本与补丁目标一致**的镜像清单中修复，而不是使用官方服务器“最新”的完整清单（后者可能是更旧的版本，例如目标是 0.0.0.39/1256 时官方最新仅为 1210）：
```bash
./cmsdl cms --patch latest /path/to/cms/client --use-backup
```
由于清单按版本匹配，显式目标（如 `--patch 0.0.0.39`）同样可以修复，`--purge-wz-files` 也会使用同一清单，避免把新版本的文件当成多余文件删除。如果没有任何镜像发布目标版本，打补丁会直接报错而不会混用版本。不指定该参数时行为与之前完全一致。

当修复需要下载某个特定版本的原始文件时，也会检查启动器的**默认版本**：如果在线客户端列表中没有版本发布该版本（例如该版本已从官方服务器隐藏），则会使用启动器初始客户端列表中指定的版本——前提是该清单头部记录的版本与所需版本一致。

### 升级路径检查
在更新之前，可以先检查更新到指定版本所需的增量补丁是否比直接下载该版本的完整客户端更小：
```bash
./cmsdl cms --upgrade-path-check latest /path/to/cms/client
./cmsdl cms_cw --upgrade-path-check latest /path/to/cms_cw/client
./cmsdl tms --upgrade-path-check latest /path/to/tms/client
```

第一个参数是目标版本（CMS/CMS_CW 形如 `0.0.0.22`，TMS 形如 `281`）或 `latest`。程序会从客户端目录读取当前版本（CMS 读取 `LocalVersion3.xml`，读取失败时回退到 `Base.wz`；TMS 读取 `Data/Base/Base.wz`）。

加上 `--verbose`（或 `-v`）还会列出所有将被应用的补丁，以及每个补丁文件的大小。

当升级路径不大于完整客户端时，程序会打印建议执行的命令：
```
current version: 278
target version:  282
patches needed:  2 (9.19 GiB)
full client:     version V282 (67.74 GiB)
you may apply the patch with cmsdl.exe tms --patch 282 B:\tms_upgtest
```

退出代码：

| 代码 | 含义 |
| ---- | ---- |
| 0 | 补丁总大小不超过完整客户端。 |
| 1 | 找不到可用的补丁。 |
| 2 | 所需补丁比完整客户端更大，建议重新下载。 |
| 3 | 无法读取当前客户端版本。 |
| 4 | 指定的目标版本早于当前客户端版本。 |
| 100 | 无法访问补丁服务器（重试后仍然失败）。 |

说明：
- CMS/CMS_CW 会与该目标版本对应的完整客户端比较。如果该完整客户端尚未发布，则改用最近已发布的客户端（会标注为回退）。
- TMS 只发布最新完整客户端的清单，因此指定具体版本时会跳过完整客户端比较。使用 `latest` 时，如果最新完整客户端还没有对应的补丁，程序会回退到补丁服务器上实际可到达的最后一个版本。
- 对于 TMS，最新版本的独立可执行文件热修复（`ExePatch.dat`）始终计入补丁总大小（无论客户端原本就是最新版本，还是刚刚更新到最新版本，更新器都会在最后应用它）。
- Windows 安装程序在更新前（图形界面模式）会自动执行此检查；当没有可用补丁，或补丁比客户端本身更大时，会提示重新安装完整客户端。

### 额外说明
如果你想确保cmsdl走网游加速器，请将 cmsdl 程序更名为 MapleStory.exe，以便网游加速器捕捉到。

如果你看到SSL错误，你可以加上参数 `--allow-insecure`（不推荐）。

如果你想走代理下载，可以加上参数 `--proxy` 以通过系统代理下载。或者你也可以自行指定代理服务器地址： `socks5://127.0.0.1:9000`

## 编译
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
- [rslocalehook](https://github.com/HikariCalyx/rslocalehook)，用于以简体中文区域设置启动游戏的 Locale Remulator Rust 移植版
- [choyang](https://x.com/choyang___) & [shio_rice](https://x.com/shio_rice0) for splash screen
- GUI part used [Maplestory OTF fonttype](https://maplestory.nexon.com/Media/Font)