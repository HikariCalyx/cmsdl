# cmsdl

> CMSDL 現已視為功能開發完成。除非發現破壞性變更，否則將不再提供新的功能更新。

一款為大中華區蘑菇遊戲設計的下載器。

*本專案未獲得SQ Games和Black Orange Games的官方支持或認可*

## 為什麼要開發這個？
我完全不想用SQ Games官方開發的臃腫啟動器。開發的主要目標是作為官方啟動器的完全替代品。

如需了解它的開發過程，請查看 chat_records 目錄。

## 我能否將CMSDL整合進我的專案？
只要不是用於遊戲作弊，我們歡迎您將 CMSDL 整合進您的專案。

## 我會因為使用它而被營運商封鎖帳號嗎？

不會。本程式設計上所需的權限極低，完全不需要提升權限。使用 cmsdl 啟動遊戲後，cmsdl 會在遊戲啟動後自動關閉。此外，自 2023 年起，所有地區的蘑菇遊戲都已實裝防篡改機制：如果遊戲資料損毀或被修改，伺服器將拒絕您登入遊戲。

歡迎查看原始碼。如果您仍對安全性有疑慮，那就不要使用。

我們不歡迎外掛玩家。

## 使用方法
### 陸服 (冒險島 Online)
- 檢查最新的CMS客戶端：
```bash
./cmsdl cms --check
```

- 下載/修復/檢查CMS客戶端：
```bash
./cmsdl cms --download /path/to/cms/client
```

如果下載中斷，重新開啟時會從中斷的地方繼續。

- 只下載所有路徑中包含_Canvas，String，Reactor的檔案到 /path/to/cms/client：
```bash
./cmsdl cms --download /path/to/cms/client --filter="_Canvas:String:Reactor"
```

- 只下載所有路徑中不包含_Canvas，String，Reactor的檔案到 /path/to/cms/client：
```bash
./cmsdl cms --download /path/to/cms/client --filter="_Canvas:String:Reactor" --invert-filter
```

- 只下載所有路徑中所有以 .wz 結尾的檔案，以及 Maple 開頭的檔案到 /path/to/cms/client：
```bash
./cmsdl cms --download /path/to/cms/client --filter-regex=".wz$":"^Maple"
```

- 只下載所有路徑中所有不以 .wz 結尾的檔案，且不以 Maple 開頭的檔案到 /path/to/cms/client：
```bash
./cmsdl cms --download /path/to/cms/client --filter-regex=".wz$":"^Maple" --invert-filter
```

- 查看已有的更新檔
```bash
./cmsdl cms --patch list
```

- 更新CMS客戶端到最新版本（包括minor patch），如果需要，請在更新完成後啟動客戶端：
```bash
./cmsdl cms --patch latest /path/to/cms/client [--launch-after-patching]
```

- 建立啟動捷徑（僅限 Windows）：
```bash
./cmsdl cms --create-shortcut /path/to/cms/client
```


### 陸服懷舊服 (cms_cw)
`cms_cw`（冒險島懷舊服 / MapleStory Classic World CN）支援與 `cms` 相同的指令：
```bash
./cmsdl cms_cw --check
./cmsdl cms_cw --download /path/to/cms_cw/client
./cmsdl cms_cw --patch latest /path/to/cms_cw/client
./cmsdl cms_cw --create-shortcut /path/to/cms_cw/client
```

任何需要指定大區的指令都可以用 `cms_cw` 替代 `cms`，包括下方的升級路徑檢查。

### 台服 (新楓之谷)
- `tms_qa` 與 `tms` 使用相同的指令和行為，但會從 `productInfo_qa.json` 取得 QA 清單。

- `--patch latest` 與 `--upgrade-path-check latest` 會同時參考正式清單與 QA 清單來解析 `latest`：僅出現在 QA 清單中的預發布版本會作為目標版本，完整客戶端大小也取自該清單。若更新伺服器尚未發布可到達該版本的更新檔，指令會以「no applicable patch」停止，而不會退回舊版本。

- 檢查最新的TMS客戶端：
```bash
./cmsdl tms --check
```

- 下載/修復/檢查TMS客戶端：
```bash
./cmsdl tms --download /path/to/tms/client
```

客戶端主程式會保持最新：當 `MapleStory.exe` 缺失，或仍是清單中列出的原始版本時，會改為下載並安裝目前版本對應的獨立主程式 Hotfix（`ExePatch.dat`）；已被 Hotfix 替換過的主程式不會被再次覆蓋。

更新檔下載（包括體積較大的增量更新檔）如果中斷，下次執行更新時會從中斷處繼續，而不會從頭重新下載。如果更新檔已下載並解壓縮，即使套用過程被中斷，下次也會直接重用已解壓縮的更新檔，不再重新下載。

- 只下載所有路徑中包含_Canvas，String，Reactor的檔案到 /path/to/tms/client：
```bash
./cmsdl tms --download /path/to/tms/client --filter="_Canvas:String:Reactor"
```

- 只下載所有路徑中不包含_Canvas，String，Reactor的檔案到 /path/to/tms/client：
```bash
./cmsdl tms --download /path/to/tms/client --filter="_Canvas:String:Reactor" --invert-filter
```

- 只下載所有路徑中所有以 .wz 結尾的檔案，以及 Maple 開頭的檔案到 /path/to/tms/client：
```bash
./cmsdl tms --download /path/to/tms/client --filter-regex=".wz$":"^Maple"
```

- 只下載所有路徑中所有不以 .wz 結尾的檔案，且不以 Maple 開頭的檔案到 /path/to/tms/client：
```bash
./cmsdl tms --download /path/to/tms/client --filter-regex=".wz$":"^Maple" --invert-filter
```

### 儲存清單檔案
儲存對應大區的清單檔案，方便檢視或在離線環境中使用：
```bash
./cmsdl cms --save-manifest /path/to/client_all_files_list.dat --build 1210
./cmsdl cms_cw --save-manifest /path/to/cms_cw/manifest
./cmsdl tms --save-manifest /path/to/productInfo.json
./cmsdl tms_qa --save-manifest /path/to/tms_qa/manifest
```

`cms`/`cms_cw` 儲存的是 `client_all_files_list.dat`，可用 `--build` 指定版本（省略時使用最新版本）；`tms`/`tms_qa` 儲存的是 `productInfo.json`。當路徑是已存在的目錄（或以路徑分隔符結尾）時，檔案會以其原始檔名儲存到該目錄中。目標位置既有的同名檔案會被直接覆寫。

對於 `cms`/`cms_cw`，使用 `--build-since <NUMBER>` 會從該版本一路儲存到最新版本，每個版本各佔一個子目錄：
```bash
./cmsdl cms --save-manifest /path/to/manifests --build-since 900
# /path/to/manifests/900/client_all_files_list.dat
# /path/to/manifests/920/client_all_files_list.dat
# ...
```
伺服器上不存在的版本會被略過。此模式下不能同時使用 `--build`。

### 重新產生清單檔案
從已安裝的客戶端重新產生 `client_all_files_list.dat`，例如清單檔案被刪除後需要還原時：
```bash
./cmsdl cms --generate-manifest /path/to/cms/client --build 1210 -o client_all_files_list.dat
./cmsdl cms_cw --generate-manifest /path/to/cms_cw/client --build 1266 -o manifest.dat
```

客戶端目錄為位置參數，`-o/--output` 為必填。`--build <NUMBER>` 同樣為必填，因為版本號只存在於清單檔頭中，請填入該客戶端下載時對應的版本。版本字串會從客戶端的 `LocalVersion3.xml` 讀取。對應大區資料目錄（CMS 為 `mxd`，CMS CW 為 `mxdclassic`）下的每個檔案都會寫入其大小與 MD5；補丁程式的 `DataBk` 備份目錄與 `.incomplete` 標記檔案會被略過。當 `-o` 是已存在的目錄（或以路徑分隔符結尾）時，`client_all_files_list.dat` 會寫入該目錄中。目標位置既有的同名檔案會被直接覆寫。

### 從備份清單檔案下載
如果官方清單介面無法使用（或某個版本已從官方清單中下架），可以搭配 `--use-backup` 使用鏡像的清單檔案：
```bash
./cmsdl cms --download /path/to/cms/client --use-backup
./cmsdl cms --download /path/to/cms/client --use-backup --build 1256
./cmsdl tms --download /path/to/tms/client --use-backup --build 284
```

清單檔案同時鏡像在 GitHub 與 Gitee 的 `HikariCalyx/cmsdl_manifest` 儲存庫中。內容優先從 GitHub raw 位址讀取（`https://raw.githubusercontent.com/HikariCalyx/cmsdl_manifest/main/manifests/<region>/<build>/`，`cms`/`cms_cw` 為 `client_all_files_list.dat`，`tms`/`tms_qa` 為 `productInfo.json`），失敗時回退到 Gitee（`https://gitee.com/HikariCalyx/cmsdl_manifest/raw/main/manifests/...`）。可用版本為兩個儲存庫 API 查詢結果的聯集。省略 `--build`（或使用 `default`）時會使用鏡像中的最新版本。設定 `GITHUB_TOKEN`/`GH_TOKEN` 和/或 `GITEE_TOKEN` 可以提高 API 速率限制。只有清單檔案來自鏡像，客戶端檔案仍依清單中記錄的位址下載。

`--check --use-backup` 可以在不下載的情況下查詢鏡像：
```bash
./cmsdl cms --check --use-backup                      # 鏡像中的最新版本
./cmsdl cms --check --use-backup --build 1210         # 指定的鏡像版本
./cmsdl cms --check --use-backup --build-since 1200   # 列出從 1200 開始的鏡像版本
./cmsdl tms --check --use-backup --json
```

不使用 `--use-backup` 時也會自動回退：如果 `--check --build <NUMBER>` 指定的版本已不再由官方伺服器提供（例如已隱藏的 1256），cmsdl 會自動從備份鏡像讀取該版本，並在結果中標記 `(backup)`。如果完全無法查詢官方伺服器且未指定 `--build`，則使用鏡像中的最新版本。

`--check --build-since` 會同時查詢官方伺服器與備份鏡像並列出兩者的聯集。僅存在於鏡像中的版本（例如已隱藏的版本）會在 `LAST-MODIFIED` 欄顯示 `(backup)`；JSON 輸出保持原有結構，對這些版本輸出 `"last_modified": null`。使用 `--json` 時不會再向 stderr 輸出警告等診斷訊息：
```bash
./cmsdl cms --check --build-since 1200
```

`--download` 同樣會回退：當官方伺服器無法提供指定版本（或無法取得 TMS 清單）時，會使用備份清單下載客戶端。如果官方與鏡像都無法提供該版本，目標目錄不會留下 `.incomplete` 標記。

打補丁時不會自動使用鏡像，只有明確指定 `--patch --use-backup`（cms/cms_cw）才會：無法修補的檔案將改為從**版本與補丁目標一致**的鏡像清單修復，而不是使用官方伺服器「最新」的完整清單（後者可能是較舊的版本，例如目標是 0.0.0.39/1256 時官方最新僅為 1210）：
```bash
./cmsdl cms --patch latest /path/to/cms/client --use-backup
```
由於清單依版本比對，明確指定的目標（如 `--patch 0.0.0.39`）同樣可以修復，`--purge-wz-files` 也會使用同一份清單，避免把新版本的檔案當成多餘檔案刪除。如果沒有任何鏡像發佈目標版本，打補丁會直接報錯而不會混用版本。未指定此參數時行為與以往完全相同。

當修復需要下載某個特定版本的原始檔案時，也會檢查啟動器的**預設版本**：如果在線客戶端清單中沒有版本發佈該版本（例如該版本已從官方伺服器隱藏），則會使用啟動器初始客戶端清單中指定的版本——前提是該清單標頭記錄的版本與所需版本一致。

### 升級路徑檢查
在更新之前，可以先檢查更新到指定版本所需的增量更新檔是否比直接下載該版本的完整客戶端更小：
```bash
./cmsdl cms --upgrade-path-check latest /path/to/cms/client
./cmsdl cms_cw --upgrade-path-check latest /path/to/cms_cw/client
./cmsdl tms --upgrade-path-check latest /path/to/tms/client
```

第一個參數是目標版本（CMS/CMS_CW 形如 `0.0.0.22`，TMS 形如 `281`）或 `latest`。程式會從客戶端目錄讀取目前版本（CMS 讀取 `LocalVersion3.xml`，讀取失敗時回退到 `Base.wz`；TMS 讀取 `Data/Base/Base.wz`）。

加上 `--verbose`（或 `-v`）還會列出所有將被套用的更新檔，以及每個更新檔的大小。

當升級路徑不大於完整客戶端時，程式會印出建議執行的指令：
```
current version: 278
target version:  282
patches needed:  2 (9.19 GiB)
full client:     version V282 (67.74 GiB)
you may apply the patch with cmsdl.exe tms --patch 282 B:\tms_upgtest
```

退出代碼：

| 代碼 | 含義 |
| ---- | ---- |
| 0 | 更新檔總大小不超過完整客戶端。 |
| 1 | 找不到可用的更新檔。 |
| 2 | 所需更新檔比完整客戶端更大，建議重新下載。 |
| 3 | 無法讀取目前客戶端版本。 |
| 4 | 指定的目標版本早於目前客戶端版本。 |
| 100 | 無法存取更新伺服器（重試後仍然失敗）。 |

說明：
- CMS/CMS_CW 會與該目標版本對應的完整客戶端比較。如果該完整客戶端尚未發布，則改用最近已發布的客戶端（會標註為回退）。
- TMS 只發布最新完整客戶端的清單，因此指定具體版本時會跳過完整客戶端比較。使用 `latest` 時，如果最新完整客戶端還沒有對應的更新檔，程式會回退到更新伺服器上實際可到達的最後一個版本。
- 對於 TMS，最新版本的獨立可執行檔熱修復（`ExePatch.dat`）一律計入更新檔總大小（無論客戶端原本就是最新版本，還是剛剛更新到最新版本，更新程式都會在最後套用它）。
- Windows 安裝程式在更新前（圖形介面模式）會自動執行此檢查；當沒有可用更新檔，或更新檔比客戶端本身更大時，會提示重新安裝完整客戶端。

### 額外說明
如果你想確保cmsdl走遊戲加速器，請將 cmsdl 程式更名為 MapleStory.exe，以便遊戲加速器捕捉到。

如果你看到SSL錯誤，你可以加上參數 `--allow-insecure`（不建議）。

如果你想走代理下載，可以加上參數 `--proxy` 以透過系統代理下載。或者你也可以自行指定代理伺服器位址： `socks5://127.0.0.1:9000`

## 編譯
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
- [rslocalehook](https://github.com/HikariCalyx/rslocalehook)，用於以簡體中文地區設定啟動遊戲的 Locale Remulator Rust 移植版
- [choyang](https://x.com/choyang___) & [shio_rice](https://x.com/shio_rice0) for splash screen
- GUI part used [Maplestory OTF fonttype](https://maplestory.nexon.com/Media/Font)
