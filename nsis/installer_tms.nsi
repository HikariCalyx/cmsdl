; MapleStory TW CMSDL Installer
; NSIS Installer Script

; ============================================================================
; Configuration
; ============================================================================

SetCompressor /solid /final lzma
Unicode true

!include "MUI2.nsh"
!include "x64.nsh"
!include "WinVer.nsh"
!include "LogicLib.nsh"
!include "nsDialogs.nsh"
!include "FileFunc.nsh"
!include "StrFunc.nsh"

; String helpers used by the manual-patch flow (declared before first use).
${StrLoc}
${StrTrimNewLines}

; Version
!define VERSION "6.0.3.4"

; Windows 10 builds older than this (19041 = version 2004, e.g. 14393 = 1607)
; only get a non-blocking warning: they are out of support and the game client
; may not run correctly.
!define MIN_RECOMMENDED_WIN10_BUILD 19041

; Process exit codes reported by the Windows loader when a required DLL (e.g.
; VCRUNTIME140.dll) cannot be found (0xC0000135), in signed and unsigned form.
!define STATUS_DLL_NOT_FOUND "-1073741515"
!define STATUS_DLL_NOT_FOUND_ALT "3221225781"

; Product Info (English)
!define PRODUCT_NAME "MapleStory TW"

; Product Info (Traditional Chinese)
!define PRODUCT_NAME_ZH "新楓之谷"

; Registry key (no spaces)
!define REG_KEY "MapleStoryTW"

; Official (Gamania) launcher registry key. Its REG_SZ "Path" value is the
; full path to the game executable (e.g. N:\MapleStoryTW\MapleStory.exe);
; .onInit uses the containing folder as the default install directory.
!define OFFICIAL_REG_KEY "Software\Gamania\MapleStory"

!define PRODUCT_PUBLISHER "Hikari Calyx Tech"
!define PRODUCT_WEB_SITE "https://github.com/HikariCalyx/cmsdl"

; Installation Directory default (resolved to the actual system drive at runtime)
!define INSTALL_DIR "C:"

; Installer Icon - must be defined before MUI2 settings
!define MUI_ICON "icon.ico"
!define MUI_UNICON "icon.ico"

; Welcome/Finish page bitmap (left-side image)
!define MUI_WELCOMEFINISHPAGE_BITMAP "tms_inst.bmp"

; ============================================================================
; Variables
; ============================================================================

; Operation mode: "1" = Install (full download), "2" = Update (patch), "3" = Update CMSDL, "4" = MSVC
Var InstallMode
Var Dialog
Var RadioInstall
Var RadioUpdate
Var RadioUpdateCMSDL
Var RadioMSVC
Var RadioFixLogin
Var ComboDownloadVariant
Var DownloadRegion
Var CheckConsole
Var NoGuiFlag
Var CloseFlag
Var CheckGamingVPN
Var CheckSystemProxy
Var CheckPortable
Var GamingVPNFlag
Var ProxyFlag
Var PortableFlag
; Manual patch file flow (checkbox, selected file, resulting versions).
Var CheckManualPatch
Var ManualPatchFlag
Var ManualResult
Var ManualFromVersion
Var ManualToVersion
Var ManualPatchFile
; Result of the upgrade-path check: "patch", "reinstall" or "abort".
Var UpgradeAction
; Windows build detection (filled by GetWindowsBuild).
Var WinBuild
Var WinBuildRevision
Var WinBuildFull

; ============================================================================
; MUI2 Settings
; ============================================================================

; Installer pages
!insertmacro MUI_PAGE_WELCOME
Page custom ModeSelectPage ModeSelectPageLeave
!define MUI_PAGE_CUSTOMFUNCTION_PRE DirectoryPagePre
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

; Uninstaller pages
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

; Language - English
!insertmacro MUI_LANGUAGE "English"

; Language - Traditional Chinese
!insertmacro MUI_LANGUAGE "TradChinese"

; ============================================================================
; Language Strings - English
; ============================================================================

LangString STR_DOWNLOADING ${LANG_ENGLISH} "Downloading game files..."
LangString STR_PATCHING ${LANG_ENGLISH} "Updating game files..."
LangString STR_DOWNLOAD_FAILED ${LANG_ENGLISH} "Game file download failed with error code $0."
LangString STR_PATCH_FAILED ${LANG_ENGLISH} "Game update failed with error code $0."
LangString STR_MSVC_FAILED ${LANG_ENGLISH} "MSVC runtime installation failed with error code $0."
LangString STR_MSVC_MISSING ${LANG_ENGLISH} "The Microsoft Visual C++ runtime (VCRUNTIME140.dll) is missing. It will be installed now, then the previous operation will be retried.$\n$\nAfter you click OK, please grant the UAC permission request (if available), and do not close the upcoming PowerShell window."
LangString STR_MSVC_OUTDATED ${LANG_ENGLISH} "The installed Microsoft Visual C++ runtime is outdated. It will be updated now, then the previous operation will be retried.$\n$\nAfter you click OK, please grant the UAC permission request (if available), and do not close the upcoming PowerShell window."
LangString STR_SHORTCUT_FAILED ${LANG_ENGLISH} "Shortcut creation failed with error code $0."
LangString STR_LAUNCH_PROMPT ${LANG_ENGLISH} "Installation completed. Would you like to launch the game now?"
LangString STR_UNSUPPORTED_OS ${LANG_ENGLISH} "This application requires Windows 10 or later on x64 architecture.$\nYour system does not meet the requirements."
LangString STR_UNSUPPORTED_ARCH ${LANG_ENGLISH} "This application requires x64 architecture.$\nYour system is not x64 compatible."
LangString STR_DETECTED_OS_BUILD ${LANG_ENGLISH} "Detected OS build: "
LangString STR_OLD_BUILD_WARNING ${LANG_ENGLISH} "Your Windows 10 build might be too old to play the game.$\nPlease consider to update OS before proceed."
LangString STR_PRODUCT_NAME ${LANG_ENGLISH} "${PRODUCT_NAME}"
LangString STR_MODE_TITLE ${LANG_ENGLISH} "Choose Operation"
LangString STR_MODE_SUBTITLE ${LANG_ENGLISH} "Select whether to install or update the game."
LangString STR_MODE_INSTALL ${LANG_ENGLISH} "Install or repair (download the full game)"
LangString STR_DOWNLOAD_VARIANT_DEFAULT ${LANG_ENGLISH} "Default Version"
LangString STR_DOWNLOAD_VARIANT_NEXT ${LANG_ENGLISH} "Next Version"
LangString STR_MODE_UPDATE ${LANG_ENGLISH} "Update (update an existing game installation)"
LangString STR_MODE_UPDATE_CMSDL ${LANG_ENGLISH} "Update CMSDL"
LangString STR_MODE_MSVC ${LANG_ENGLISH} "Repair Runtime (VCRUNTIME140.dll missing, etc)"
LangString STR_MODE_FIX_LOGIN ${LANG_ENGLISH} "Fix 'unable to login to server'"
LangString STR_FIX_LOGIN_WARNING ${LANG_ENGLISH} "Doing this will cause your Internet connection on your PC being interrupted briefly. Proceed anyway?"
LangString STR_FIX_LOGIN_OK ${LANG_ENGLISH} "Please restart PC to take effect"
LangString STR_FIX_LOGIN_FAILED ${LANG_ENGLISH} "Fix failed. Please check if you have denied UAC prompt."
LangString STR_LINK_TROUBLESHOOTING ${LANG_ENGLISH} "Troubleshooting (Traditional Chinese only)"
LangString STR_USE_CONSOLE_TYPE ${LANG_ENGLISH} "Use the console-type CMSDL interface"
LangString STR_UPDATE_ABORT ${LANG_ENGLISH} "No existing game installation was found in the selected directory. Update cannot continue."
LangString STR_NO_WRITE_PERMISSION ${LANG_ENGLISH} "The target folder cannot be written to.$\nPlease run this installer with Administrator privileges."
LangString STR_METERED_WARNING ${LANG_ENGLISH} "Your network connection is metered.$\nDownloading the game may incur additional costs.$\n$\nDo you want to continue?"
LangString STR_GAMING_VPN_MODE ${LANG_ENGLISH} "Gaming VPN Mode (e.g. WTFast, ExitLag, Mudfish, etc.)"
LangString STR_SYSTEM_PROXY_MODE ${LANG_ENGLISH} "Use System Proxy"
LangString STR_PORTABLE_MODE ${LANG_ENGLISH} "Portable mode (do not create uninstaller)"
LangString STR_CLOSE_QIHOO_360_TOTAL_SECURITY ${LANG_ENGLISH} "Please close or uninstall 360 Total Security and click Retry. If you do not want to close it or cannot close it, click Abort to exit the installation."
LangString STR_CLOSE_RIOT_VANGUARD ${LANG_ENGLISH} "Please close Riot Vanguard (the anti-cheat program used by League of Legends) and click Retry. If you do not want to close it or cannot close it, click Abort to exit the installation."
LangString STR_CHECKING_UPGRADE ${LANG_ENGLISH} "Checking if upgrade path is applicable..."
LangString STR_UPGRADE_NO_PATCH ${LANG_ENGLISH} "No patches cannot be found. Would you like to reinstall the latest version of game? "
LangString STR_UPGRADE_TOO_LARGE ${LANG_ENGLISH} "Patch files required to latest version are larger than latest client, we recommend a reinstallation. Would you like to reinstall? "
LangString STR_UPGRADE_NO_CLIENT ${LANG_ENGLISH} "No valid client data can be found. Would you like to reinstall the latest version of game? "
LangString STR_UPGRADE_RETRY ${LANG_ENGLISH} "Unable to get latest patch info. Would you like to retry?"
; Manual patch file flow
LangString STR_MANUAL_PATCH_LABEL ${LANG_ENGLISH} "Use Manual Patch File"
LangString STR_MANUAL_NO_VERSION ${LANG_ENGLISH} "The current game version cannot be read from the selected folder, so the manual patch cannot be applied."
LangString STR_MANUAL_BAD_FILE ${LANG_ENGLISH} "The selected file is not a valid patch for this installation.$\n$\nExpected 00XXXto<version>.patch or MaplePatchXXXto<version>.patch, where XXX is the installed version and <version> is higher than it."
LangString STR_MANUAL_APPLYING ${LANG_ENGLISH} "Applying the manual patch file..."
LangString STR_MANUAL_PATCH_FAILED ${LANG_ENGLISH} "The manual patch may have failed (error code $0).$\n$\nWould you like to try repairing corrupted files?"
LangString STR_MANUAL_NO_REPAIR ${LANG_ENGLISH} "A repair cannot be started because the client still needs more patch files. Please use the normal update mode."
LangString STR_MANUAL_MINOR_PROMPT ${LANG_ENGLISH} "The manual patch has finished. Would you like to update the game executable (minor patch) to the latest version?"
LangString STR_MANUAL_MINOR_FAILED ${LANG_ENGLISH} "The minor patch could not be applied (error code $0)."
; Only shown to a Simplified Chinese OS (which uses the Traditional Chinese
; strings below), so this English fallback should never be displayed.
LangString STR_CN_GAMING_VPN ${LANG_ENGLISH} "You should not see this message"

; ============================================================================
; Language Strings - Traditional Chinese
; ============================================================================

LangString STR_DOWNLOADING ${LANG_TRADCHINESE} "正在下載遊戲檔案..."
LangString STR_PATCHING ${LANG_TRADCHINESE} "正在更新遊戲檔案..."
LangString STR_DOWNLOAD_FAILED ${LANG_TRADCHINESE} "遊戲檔案下載失敗，錯誤代碼：$0。"
LangString STR_PATCH_FAILED ${LANG_TRADCHINESE} "遊戲更新失敗，錯誤代碼：$0。"
LangString STR_MSVC_FAILED ${LANG_TRADCHINESE} "MSVC 運行時安裝失敗，錯誤代碼：$0。"
LangString STR_MSVC_MISSING ${LANG_TRADCHINESE} "缺少 Microsoft Visual C++ 執行階段（VCRUNTIME140.dll）。現在將自動安裝執行階段，然後重試先前的操作。$\n$\n點擊「確定」後，請允許 UAC 權限請求（如有），並請勿關閉即將開啟的 PowerShell 視窗。"
LangString STR_MSVC_OUTDATED ${LANG_TRADCHINESE} "已安裝的 Microsoft Visual C++ 執行階段版本過舊。現在將自動更新執行階段，然後重試先前的操作。$\n$\n點擊「確定」後，請允許 UAC 權限請求（如有），並請勿關閉即將開啟的 PowerShell 視窗。"
LangString STR_SHORTCUT_FAILED ${LANG_TRADCHINESE} "創建捷徑失敗，錯誤代碼：$0。"
LangString STR_LAUNCH_PROMPT ${LANG_TRADCHINESE} "安裝完成。您要立即啟動遊戲嗎？"
LangString STR_UNSUPPORTED_OS ${LANG_TRADCHINESE} "此程式需要 Windows 10 或更高版本（64位元）。$\n請升級作業系統後再使用。"
LangString STR_UNSUPPORTED_ARCH ${LANG_TRADCHINESE} "此程式需要64位元。$\n您的系統不是64位元。"
LangString STR_DETECTED_OS_BUILD ${LANG_TRADCHINESE} "偵測到的系統版本號："
LangString STR_OLD_BUILD_WARNING ${LANG_TRADCHINESE} "您的 Windows 10 版本過舊，可能無法正常遊玩遊戲。$\n建議在繼續之前更新作業系統。"
LangString STR_PRODUCT_NAME ${LANG_TRADCHINESE} "${PRODUCT_NAME_ZH}"
LangString STR_MODE_TITLE ${LANG_TRADCHINESE} "選擇操作"
LangString STR_MODE_SUBTITLE ${LANG_TRADCHINESE} "請選擇是安裝還是更新遊戲。"
LangString STR_MODE_INSTALL ${LANG_TRADCHINESE} "安裝或修復（下載完整遊戲）"
LangString STR_DOWNLOAD_VARIANT_DEFAULT ${LANG_TRADCHINESE} "預設版本"
LangString STR_DOWNLOAD_VARIANT_NEXT ${LANG_TRADCHINESE} "下一版本"
LangString STR_MODE_UPDATE ${LANG_TRADCHINESE} "更新（更新現有遊戲）"
LangString STR_MODE_UPDATE_CMSDL ${LANG_TRADCHINESE} "升級 CMSDL"
LangString STR_MODE_MSVC ${LANG_TRADCHINESE} "修復運行時（VCRUNTIME140.dll 丟失等錯誤）"
LangString STR_MODE_FIX_LOGIN ${LANG_TRADCHINESE} "修復「無法登入伺服器」"
LangString STR_FIX_LOGIN_WARNING ${LANG_TRADCHINESE} "此操作將使您電腦的網際網路連線短暫中斷。仍要繼續嗎？"
LangString STR_FIX_LOGIN_OK ${LANG_TRADCHINESE} "請重新啟動電腦以使其生效。"
LangString STR_FIX_LOGIN_FAILED ${LANG_TRADCHINESE} "修復失敗。請檢查您是否拒絕了 UAC 提示。"
LangString STR_LINK_TROUBLESHOOTING ${LANG_TRADCHINESE} "使用遇到問題了？點擊查看幫助"
LangString STR_USE_CONSOLE_TYPE ${LANG_TRADCHINESE} "使用指令樣式的CMSDL介面"
LangString STR_UPDATE_ABORT ${LANG_TRADCHINESE} "在所選目錄中未找到現有的遊戲安裝。無法繼續更新。"
LangString STR_NO_WRITE_PERMISSION ${LANG_TRADCHINESE} "無法寫入目標資料夾。$\n請以系統管理員身分執行此安裝程式。"
LangString STR_METERED_WARNING ${LANG_TRADCHINESE} "您的網路連線為按流量計費的連線。$\n下載遊戲可能會產生額外費用。$\n$\n您是否要繼續？"
LangString STR_GAMING_VPN_MODE ${LANG_TRADCHINESE} "遊戲 VPN / 加速器模式 (例如 WTFast, ExitLag, Mudfish 等)"
LangString STR_SYSTEM_PROXY_MODE ${LANG_TRADCHINESE} "使用系統代理"
LangString STR_PORTABLE_MODE ${LANG_TRADCHINESE} "可攜式模式（不產生反安裝程式）"
LangString STR_CLOSE_QIHOO_360_TOTAL_SECURITY ${LANG_TRADCHINESE} "請先關閉或解除安裝 360 Total Security，然後按「重試」。若不願關閉或無法關閉，可按「中止」結束安裝。"
LangString STR_CLOSE_RIOT_VANGUARD ${LANG_TRADCHINESE} "請先關閉 Riot Vanguard （即英雄聯盟使用的反作弊程式），然後按「重試」。若不願關閉或無法關閉，可按「中止」結束安裝。"
LangString STR_CHECKING_UPGRADE ${LANG_TRADCHINESE} "正在檢查升級路徑是否可用..."
LangString STR_UPGRADE_NO_PATCH ${LANG_TRADCHINESE} "未找到可用的更新檔。是否要重新安裝最新版本的遊戲？"
LangString STR_UPGRADE_TOO_LARGE ${LANG_TRADCHINESE} "升級到最新版本所需的更新檔比最新客戶端更大，我們建議重新安裝。是否要重新安裝？"
LangString STR_UPGRADE_NO_CLIENT ${LANG_TRADCHINESE} "未找到有效的客戶端資料。是否要重新安裝最新版本的遊戲？"
LangString STR_UPGRADE_RETRY ${LANG_TRADCHINESE} "無法取得最新的更新檔資訊。是否要重試？"
; Manual patch file flow
LangString STR_MANUAL_PATCH_LABEL ${LANG_TRADCHINESE} "使用手動更新檔"
LangString STR_MANUAL_NO_VERSION ${LANG_TRADCHINESE} "無法從所選資料夾讀取目前遊戲版本，因此無法套用手動更新檔。"
LangString STR_MANUAL_BAD_FILE ${LANG_TRADCHINESE} "所選檔案不是此安裝可用的更新檔。$\n$\n檔名必須為 00XXXto<版本>.patch 或 MaplePatchXXXto<版本>.patch，其中 XXX 為目前已安裝的版本，且 <版本> 必須高於它。"
LangString STR_MANUAL_APPLYING ${LANG_TRADCHINESE} "正在套用手動更新檔..."
LangString STR_MANUAL_PATCH_FAILED ${LANG_TRADCHINESE} "手動更新檔可能套用失敗（錯誤代碼：$0）。$\n$\n是否要嘗試修復損毀的檔案？"
LangString STR_MANUAL_NO_REPAIR ${LANG_TRADCHINESE} "用戶端仍需更多更新檔，無法開始修復。請使用一般更新模式。"
LangString STR_MANUAL_MINOR_PROMPT ${LANG_TRADCHINESE} "手動更新檔已套用完成。是否要將遊戲主程式（minor patch）更新到最新版本？"
LangString STR_MANUAL_MINOR_FAILED ${LANG_TRADCHINESE} "無法套用 minor patch（錯誤代碼：$0）。"
LangString STR_CN_GAMING_VPN ${LANG_TRADCHINESE} "您可能是中國大陸的玩家，因此我們已為您自動勾選「遊戲 VPN / 加速器模式」。$\n若您不使用遊戲加速器，可以自行取消勾選。"

; ============================================================================
; Installer Attributes
; ============================================================================

; Product name resolves at runtime based on selected language
Name "$(STR_PRODUCT_NAME) ${VERSION}"
OutFile "MapleStoryTW-${VERSION}-installer.exe"
InstallDir "${INSTALL_DIR}"
InstallDirRegKey HKCU "Software\${REG_KEY}" "InstallDir"

; No elevation required
RequestExecutionLevel user

ShowInstDetails show
ShowUnInstDetails show
BrandingText "Powered by CMSDL"

; ============================================================================
; Initialize
; ============================================================================

Function .onInit
  ; Resolve the default installation directory, in order of preference:
  ;   1. the folder holding the executable recorded by an existing official
  ;      (Gamania) install - its "Path" value is a full exe path such as
  ;      N:\MapleStoryTW\MapleStory.exe, so the parent folder is used,
  ;   2. our own previous installation path,
  ;   3. the actual system drive (e.g. D:), which cannot be resolved at
  ;      compile time because $%SystemDrive% is a Windows-only env var.
  ReadRegStr $R0 HKCU "${OFFICIAL_REG_KEY}" "Path"
  ${If} $R0 != ""
    ${GetParent} "$R0" $R0
  ${EndIf}
  ${If} $R0 == ""
    ReadRegStr $R0 HKCU "Software\${REG_KEY}" "InstallDir"
    ${If} $R0 == ""
      ReadEnvStr $R0 SystemDrive
    ${EndIf}
  ${EndIf}
  ${If} $R0 != ""
    StrCpy $INSTDIR $R0
  ${EndIf}

  ; Default operation mode is Install, using the regular TMS build.
  StrCpy $InstallMode "1"
  StrCpy $DownloadRegion "tms"

  ; Default to the graphical patcher (console mode off). In GUI mode the
  ; window auto-closes when finished; --close-after-finishing is omitted when
  ; --no-gui is selected.
  StrCpy $NoGuiFlag ""
  StrCpy $CloseFlag " --close-after-finishing"
  StrCpy $GamingVPNFlag ""
  StrCpy $ProxyFlag ""
  StrCpy $PortableFlag ""

  ; Select language based on OS language. TMS is a Traditional Chinese game, so
  ; any Chinese Windows uses Traditional Chinese:
  ;   0404 = Chinese (Traditional, Taiwan)
  ;   0C04 = Chinese (Traditional, Hong Kong SAR)
  ;   1404 = Chinese (Traditional, Macao SAR)
  ;   0804 = Chinese (Simplified, PRC)
  ;   1004 = Chinese (Simplified, Singapore)
  ; Any other OS language asks the user first, because many players run an
  ; English (or Japanese, etc.) Windows but still read Chinese.
  ; Set this first so the requirement-check message boxes are localized.
  StrCpy $LANGUAGE ${LANG_ENGLISH}
  ReadRegStr $0 HKLM "SYSTEM\CurrentControlSet\Control\Nls\Language" "Default"
  ${If} $0 == "0404"
  ${OrIf} $0 == "0C04"
  ${OrIf} $0 == "1404"
  ${OrIf} $0 == "0804"
  ${OrIf} $0 == "1004"
    StrCpy $LANGUAGE ${LANG_TRADCHINESE}
  ${Else}
    ; Bilingual question (English first, then Chinese) so either audience can
    ; answer it. Unattended installs keep English via /SD IDNO, and clicking No
    ; simply leaves the English default in place.
    MessageBox MB_YESNO|MB_ICONQUESTION "Can you read Chinese?$\n你能看懂中文嗎？" /SD IDNO IDNO langDone
    StrCpy $LANGUAGE ${LANG_TRADCHINESE}
  ${EndIf}
  langDone:

  ; A Simplified Chinese OS very likely belongs to a mainland-China player,
  ; who normally needs a gaming accelerator to reach TMS. Pre-select Gaming
  ; VPN mode and tell the user it can be turned off.
  StrCmp $0 "0804" 0 cnDone
    StrCpy $GamingVPNFlag "1"
    MessageBox MB_OK|MB_ICONINFORMATION "$(STR_CN_GAMING_VPN)"
  cnDone:

  ; Detect the Windows build number so a failed requirement check can report
  ; it, and so the details log records the exact OS the installer ran on.
  Call GetWindowsBuild

  ; Check if system is x64
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "$(STR_UNSUPPORTED_ARCH)"
    Quit
  ${EndIf}

  ; Check Windows version (Windows 10 and later)
  ${IfNot} ${AtLeastWin10}
    StrCpy $R9 "$(STR_UNSUPPORTED_OS)$\n$\n$(STR_DETECTED_OS_BUILD)$WinBuildFull"
    MessageBox MB_ICONSTOP "$R9"
    Quit
  ${EndIf}

  ; Windows 10 builds older than 2004 (19041) are long out of support and the
  ; game client may not run correctly. Warn, but let the user continue.
  ${If} $WinBuild != "unknown"
  ${AndIf} $WinBuild < ${MIN_RECOMMENDED_WIN10_BUILD}
    MessageBox MB_OK|MB_ICONEXCLAMATION "$(STR_OLD_BUILD_WARNING)" /SD IDOK
  ${EndIf}
FunctionEnd

; ============================================================================
; Helper: detect the Windows build number
; ============================================================================

; Fills:
;   $WinBuild         - build number, e.g. "26100" ("unknown" when unreadable)
;   $WinBuildRevision - UBR (revision) from the registry, empty when unknown
;   $WinBuildFull     - display string, e.g. "26100.1742"
; The registry stores the build number as a string and the revision (UBR),
; which neither GetVersionEx nor WinVer.nsh can report; ${WinVerGetBuild} is
; used as a fallback because its build value is masked to 16 bits.
Function GetWindowsBuild
  StrCpy $WinBuild ""
  StrCpy $WinBuildRevision ""
  ReadRegStr $WinBuild HKLM "SOFTWARE\Microsoft\Windows NT\CurrentVersion" "CurrentBuildNumber"
  ReadRegDWORD $WinBuildRevision HKLM "SOFTWARE\Microsoft\Windows NT\CurrentVersion" "UBR"
  ${If} $WinBuild == ""
    ${WinVerGetBuild} $WinBuild
  ${EndIf}
  ${If} $WinBuild == ""
    StrCpy $WinBuild "unknown"
  ${EndIf}
  ${If} $WinBuildRevision == ""
    StrCpy $WinBuildFull "$WinBuild"
  ${Else}
    StrCpy $WinBuildFull "$WinBuild.$WinBuildRevision"
  ${EndIf}
FunctionEnd

; ============================================================================
; Helpers: Microsoft Visual C++ runtime
; ============================================================================

; Install the Microsoft Visual C++ runtime with get_msvc.ps1 (elevated through
; UAC). The exit code of the elevated PowerShell process is stored in $0.
Function InstallMsvcRuntime
  Push $R0
  StrCpy $R0 $OUTDIR

  SetOutPath "$TEMP"
  File "..\nsis\get_msvc.ps1"
  ${DisableX64FSRedirection}
  ExecWait 'powershell.exe -ExecutionPolicy Bypass -Command "Start-Process powershell -Verb RunAs -Wait -ArgumentList @(\"-NoProfile\",\"-ExecutionPolicy\",\"Bypass\",\"-File\",\"$TEMP\get_msvc.ps1\")"' $0
  ${EnableX64FSRedirection}

  SetOutPath "$R0"
  Pop $R0
FunctionEnd

; Run update_vcredist.ps1 (version + signature check of the VC++ v14 x64
; runtime). Pushes its exit code on the stack: 0 = OK, 1 = missing/invalid,
; 2 = too old. Anything else (e.g. "error") also means the check failed.
Function CheckVcRuntime
  Push $R0
  Push $R1

  StrCpy $R1 $OUTDIR
  SetOutPath "$TEMP"
  File "..\nsis\update_vcredist.ps1"
  SetOutPath "$R1"

  ${DisableX64FSRedirection}
  nsExec::ExecToLog 'powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$TEMP\update_vcredist.ps1"'
  ${EnableX64FSRedirection}
  Pop $R0

  Pop $R1
  Exch $R0
FunctionEnd

; Make sure the Microsoft Visual C++ v14 x64 runtime is present, recent enough
; and validly signed. When update_vcredist.ps1 does not return 0, install the
; runtime with get_msvc.ps1 and run the same check again.
Function EnsureCmsdlRuntime
  Push $R0

  Call CheckVcRuntime
  Pop $R0
  ${If} $R0 != "0"
    ${If} $R0 == "2"
      MessageBox MB_OK|MB_ICONINFORMATION "$(STR_MSVC_OUTDATED)" /SD IDOK
    ${Else}
      MessageBox MB_OK|MB_ICONINFORMATION "$(STR_MSVC_MISSING)" /SD IDOK
    ${EndIf}
    Call InstallMsvcRuntime
    StrCmp $0 "0" +3
      MessageBox MB_ICONSTOP "$(STR_MSVC_FAILED)"
      Abort
    Call CheckVcRuntime
    Pop $R0
    ${If} $R0 != "0"
      MessageBox MB_ICONSTOP "$(STR_MSVC_FAILED)"
      Abort
    ${EndIf}
  ${EndIf}

  Pop $R0
FunctionEnd

; ============================================================================
; Mode Selection Page (Install vs Update)
; ============================================================================

Function ModeSelectPage
  !insertmacro MUI_HEADER_TEXT "$(STR_MODE_TITLE)" "$(STR_MODE_SUBTITLE)"

  nsDialogs::Create 1018
  Pop $Dialog
  StrCmp $Dialog "error" modeDone

  ${NSD_CreateRadioButton} 10u 4u 185u 12u "$(STR_MODE_INSTALL)"
  Pop $RadioInstall
  ${NSD_OnClick} $RadioInstall OnModeRadioChange

  ; Download variant selector (only meaningful for Install mode): the default
  ; TMS build or the next (QA) build. Disabled for all other operation modes.
  ${NSD_CreateDropList} 200u 4u 85u 40u ""
  Pop $ComboDownloadVariant
  ${NSD_CB_AddString} $ComboDownloadVariant "$(STR_DOWNLOAD_VARIANT_DEFAULT)"
  ${NSD_CB_AddString} $ComboDownloadVariant "$(STR_DOWNLOAD_VARIANT_NEXT)"
  ${NSD_OnChange} $ComboDownloadVariant OnDownloadVariantChange
  ${If} $DownloadRegion == "tms_qa"
    SendMessage $ComboDownloadVariant ${CB_SETCURSEL} 1 0
  ${Else}
    SendMessage $ComboDownloadVariant ${CB_SETCURSEL} 0 0
  ${EndIf}

  ${NSD_CreateRadioButton} 10u 20u 180u 12u "$(STR_MODE_UPDATE)"
  Pop $RadioUpdate
  ${NSD_OnClick} $RadioUpdate OnModeRadioChange

  ; Manual patch file checkbox. Only meaningful for Update mode (it applies a
  ; user-supplied .patch file to an existing installation instead of
  ; downloading the update), so it sits next to that radio button and is
  ; disabled for every other mode.
  ${NSD_CreateCheckbox} 195u 20u 100u 12u "$(STR_MANUAL_PATCH_LABEL)"
  Pop $CheckManualPatch
  StrCmp $ManualPatchFlag "1" 0 +2
    ${NSD_Check} $CheckManualPatch

  ${NSD_CreateRadioButton} 10u 36u 95% 12u "$(STR_MODE_UPDATE_CMSDL)"
  Pop $RadioUpdateCMSDL
  ${NSD_OnClick} $RadioUpdateCMSDL OnModeRadioChange
  ${NSD_CreateRadioButton} 10u 52u 95% 12u "$(STR_MODE_MSVC)"
  Pop $RadioMSVC
  ${NSD_OnClick} $RadioMSVC OnModeRadioChange
  ; Network reset for "unable to login to server" errors. Calls
  ; reset_network.ps1, which needs Administrator rights (UAC prompt).
  ${NSD_CreateRadioButton} 10u 68u 95% 12u "$(STR_MODE_FIX_LOGIN)"
  Pop $RadioFixLogin
  ${NSD_OnClick} $RadioFixLogin OnModeRadioChange

  ; Console-mode opt-in checkbox (always available). When checked, the created
  ; shortcut and the post-install launch pass --no-gui so the patcher runs in
  ; the console instead of the graphical window.
  ${NSD_CreateCheckbox} 10u 84u 95% 12u "$(STR_USE_CONSOLE_TYPE)"
  Pop $CheckConsole
  ; Restore previous state if the user went back.
  StrCmp $NoGuiFlag " --no-gui" 0 +2
    ${NSD_Check} $CheckConsole

  ; Gaming VPN Mode checkbox. When checked, cmsdl is extracted to $TEMP
  ; as MapleStory.exe so gaming VPN software can detect and route it.
  ${NSD_CreateCheckbox} 10u 98u 95% 12u "$(STR_GAMING_VPN_MODE)"
  Pop $CheckGamingVPN
  StrCmp $GamingVPNFlag "1" 0 +2
    ${NSD_Check} $CheckGamingVPN

  ; System Proxy Mode checkbox. When checked, --proxy is added to the
  ; command line so cmsdl uses the configured system proxy.
  ${NSD_CreateCheckbox} 10u 112u 95% 12u "$(STR_SYSTEM_PROXY_MODE)"
  Pop $CheckSystemProxy
  StrCmp $ProxyFlag " --proxy" 0 +2
    ${NSD_Check} $CheckSystemProxy

  ; Portable Mode checkbox. When checked, no uninstaller or registry entries
  ; are created - the game directory can be moved or deleted freely.
  ${NSD_CreateCheckbox} 10u 126u 95% 12u "$(STR_PORTABLE_MODE)"
  Pop $CheckPortable
  StrCmp $PortableFlag "1" 0 +2
    ${NSD_Check} $CheckPortable

  ; Restore previous selection
  StrCmp $InstallMode "2" selUpdate
  StrCmp $InstallMode "3" selUpdateCMSDL
  StrCmp $InstallMode "4" selMSVC
  StrCmp $InstallMode "5" selFixLogin
    ${NSD_Check} $RadioInstall
    Goto modeShow
  selUpdate:
    ${NSD_Check} $RadioUpdate
    Goto modeShow
  selUpdateCMSDL:
    ${NSD_Check} $RadioUpdateCMSDL
    Goto modeShow
  selMSVC:
    ${NSD_Check} $RadioMSVC
    Goto modeShow
  selFixLogin:
    ${NSD_Check} $RadioFixLogin

  modeShow:
  Call UpdateModeDependentUI
  nsDialogs::Show
  modeDone:
FunctionEnd

Function ModeSelectPageLeave
  ${NSD_GetState} $RadioUpdate $0
  StrCmp $0 "1" setUpdate
  ${NSD_GetState} $RadioUpdateCMSDL $0
  StrCmp $0 "1" setUpdateCMSDL
  ${NSD_GetState} $RadioMSVC $0
  StrCmp $0 "1" setMSVC
  ${NSD_GetState} $RadioFixLogin $0
  StrCmp $0 "1" setFixLogin
    StrCpy $InstallMode "1"
    Goto leaveDone
  setUpdate:
    StrCpy $InstallMode "2"
    Goto leaveDone
  setUpdateCMSDL:
    StrCpy $InstallMode "3"
    Goto leaveDone
  setMSVC:
    StrCpy $InstallMode "4"
    Goto leaveDone
  setFixLogin:
    StrCpy $InstallMode "5"
  leaveDone:
    ; Persist the selected download variant for the install-mode download.
    Call SaveDownloadVariant

    ; Console-mode checkbox: set the --no-gui flag when checked. In GUI mode
    ; also request auto-close after patching; omit it when --no-gui is set.
    ${NSD_GetState} $CheckConsole $0
    ${If} $0 == 1
      StrCpy $NoGuiFlag " --no-gui"
      StrCpy $CloseFlag ""
    ${Else}
      StrCpy $NoGuiFlag ""
      StrCpy $CloseFlag " --close-after-finishing"
    ${EndIf}

    ; Gaming VPN Mode checkbox
    ${NSD_GetState} $CheckGamingVPN $0
    ${If} $0 == 1
      StrCpy $GamingVPNFlag "1"
    ${Else}
      StrCpy $GamingVPNFlag ""
    ${EndIf}

    ; System Proxy Mode checkbox
    ${NSD_GetState} $CheckSystemProxy $0
    ${If} $0 == 1
      StrCpy $ProxyFlag " --proxy"
    ${Else}
      StrCpy $ProxyFlag ""
    ${EndIf}

    ; Portable Mode checkbox
    ${NSD_GetState} $CheckPortable $0
    ${If} $0 == 1
      StrCpy $PortableFlag "1"
    ${Else}
      StrCpy $PortableFlag ""
    ${EndIf}

    ; Manual patch file checkbox
    ${NSD_GetState} $CheckManualPatch $0
    ${If} $0 == 1
      StrCpy $ManualPatchFlag "1"
    ${Else}
      StrCpy $ManualPatchFlag ""
    ${EndIf}
FunctionEnd

; Enable/disable the controls that only apply to some operation modes. The
; download variant applies to Install mode; the manual patch file applies to
; Update mode only.
Function UpdateModeDependentUI
  ${NSD_GetState} $RadioInstall $0
  ${If} $0 == 1
    System::Call "user32::EnableWindow(p $ComboDownloadVariant, i 1)"
  ${Else}
    System::Call "user32::EnableWindow(p $ComboDownloadVariant, i 0)"
  ${EndIf}
  ${NSD_GetState} $RadioUpdate $0
  ${If} $0 == 1
    System::Call "user32::EnableWindow(p $CheckManualPatch, i 1)"
  ${Else}
    System::Call "user32::EnableWindow(p $CheckManualPatch, i 0)"
  ${EndIf}
FunctionEnd

; Radio button click callback. The control handle is pushed onto the stack
; before the callback runs; pop it before calling the shared updater.
Function OnModeRadioChange
  Pop $0
  Call UpdateModeDependentUI
FunctionEnd

; Combo box change callback (the control handle is pushed onto the stack).
Function OnDownloadVariantChange
  Pop $0
  Call SaveDownloadVariant
FunctionEnd

; Persist the selected download variant as a region token:
; index 0 (Default Version) -> "tms", index 1 (Next Version) -> "tms_qa".
Function SaveDownloadVariant
  SendMessage $ComboDownloadVariant ${CB_GETCURSEL} 0 0 $0
  ${If} $0 == 1
    StrCpy $DownloadRegion "tms_qa"
  ${Else}
    StrCpy $DownloadRegion "tms"
  ${EndIf}
FunctionEnd

; Skip the directory page only for modes that don't need an install path.
; MSVC mode (4) installs to a temp folder. Update CMSDL (3) must still let the
; user pick the directory so the updated cmsdl.exe lands in the game folder.
Function DirectoryPagePre
  ; MSVC repair (4) and the network-reset fix (5) need no install path.
  StrCmp $InstallMode "4" 0 +2
    Abort
  StrCmp $InstallMode "5" 0 +2
    Abort
FunctionEnd

; ============================================================================
; Shared: write registry info and uninstaller
; ============================================================================

Function WriteRegInfo
  WriteRegStr HKCU "Software\${REG_KEY}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\${REG_KEY}" "Version" "${VERSION}"
  ; Store the localized product name so the uninstaller can locate shortcuts
  WriteRegStr HKCU "Software\${REG_KEY}" "ProductName" "$(STR_PRODUCT_NAME)"

  ; Add uninstall information to Control Panel
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${REG_KEY}" "DisplayName" "$(STR_PRODUCT_NAME)"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${REG_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${REG_KEY}" "Publisher" "${PRODUCT_PUBLISHER}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${REG_KEY}" "UninstallString" "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${REG_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${REG_KEY}" "DisplayIcon" "$INSTDIR\cmsdl.exe"

  ; Write uninstaller
  WriteUninstaller "$INSTDIR\Uninstall.exe"
FunctionEnd

; ============================================================================
; 360 Total Security detection
; ============================================================================

Function CheckQihoo360
  ; Detect 360 Total Security / Qihoo 360 Safeguard tray processes.
  ; tasklist enumerates running processes; findstr exits with 0 when it
  ; matches 360Tray.exe or QHSafeTray.exe, and 1 when neither is running.
  checkQihooLoop:
  nsExec::ExecToStack 'cmd /C tasklist /FO CSV /NH | findstr /I /C:$\"360Tray.exe$\" /C:$\"QHSafeTray.exe$\"'
  Pop $R0   ; exit code: 0 = running, 1 = not running
  Pop $R1   ; stdout (discard)
  StrCmp $R0 "0" qihooRunning qihooDone

  qihooRunning:
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(STR_CLOSE_QIHOO_360_TOTAL_SECURITY)" IDRETRY checkQihooLoop
  ; The user cannot close it - abort the installation.
  Abort

  qihooDone:
FunctionEnd

; ============================================================================
; 360 Total Security detection
; ============================================================================

Function CheckRiotVanguard
  ; Detect Riot Vanguard tray process.
  ; tasklist enumerates running processes; findstr exits with 0 when it
  ; matches RiotClientServices.exe, and 1 when it is not running.
  checkVanguardLoop:
  nsExec::ExecToStack 'cmd /C tasklist /FO CSV /NH | findstr /I /C:$\"vgtray.exe$\"'
  Pop $R0   ; exit code: 0 = running, 1 = not running
  Pop $R1   ; stdout (discard)
  StrCmp $R0 "0" vanguardRunning vanguardDone

  vanguardRunning:
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(STR_CLOSE_RIOT_VANGUARD)" IDRETRY checkVanguardLoop
  ; The user cannot close it - abort the installation.
  Abort

  vanguardDone:
FunctionEnd

; ============================================================================
; Install directory write-permission check
; ============================================================================

Function CheckInstallDirWritable
  ; The installer is not elevated (RequestExecutionLevel user), so a target
  ; such as C:\Program Files cannot be written to without Administrator
  ; rights. MSVC repair (4) and the network-reset fix (5) don't use $INSTDIR.
  StrCmp $InstallMode "4" writableDone
  StrCmp $InstallMode "5" writableDone

  ; 1) The folder must exist and accept new files.
  ClearErrors
  CreateDirectory "$INSTDIR"
  FileOpen $0 "$INSTDIR\cmsdl_write_test" w
  IfErrors writableFail 0
  FileClose $0
  Delete "$INSTDIR\cmsdl_write_test"

  ; 2) An existing target file must be replaceable too. Near C:\Program Files
  ;    a folder often allows creating new files while denying changes to
  ;    existing ones, so probing a new file alone misses an earlier cmsdl.exe
  ;    that cannot be overwritten. Opening for append checks the write
  ;    permission without modifying the file.
  IfFileExists "$INSTDIR\cmsdl.exe" 0 writableDone
  ClearErrors
  FileOpen $0 "$INSTDIR\cmsdl.exe" a
  IfErrors writableFail 0
  FileClose $0
  Goto writableDone

  writableFail:
  MessageBox MB_ICONSTOP "$(STR_NO_WRITE_PERMISSION)"
  Abort

  writableDone:
FunctionEnd

; ============================================================================
; Upgrade path check and reinstallation (GUI update mode)
; ============================================================================

; Run `tms --upgrade-path-check latest` for the current client and decide how
; to proceed. The outcome is stored in $UpgradeAction:
;   "patch"     - apply patches normally (also the fallback for errorlevel 0)
;   "reinstall" - the caller should reinstall the full client
;   "abort"     - stop the installation
; Errorlevel 100 keeps asking the user to retry until it succeeds or is cancelled.
Function CheckUpgradePath
  cupRetry:
    DetailPrint "$(STR_CHECKING_UPGRADE)"
    ; nsExec runs the check hidden (no console window) and logs its output to
    ; the details pane; the exit code is popped from the stack.
    StrCmp $GamingVPNFlag "1" 0 cupDirectCheck
      nsExec::ExecToLog '"$TEMP\MapleStory.exe" tms --upgrade-path-check latest "$INSTDIR"$ProxyFlag'
      Pop $0
      Goto cupDecide
    cupDirectCheck:
      nsExec::ExecToLog '"$INSTDIR\cmsdl.exe" tms --upgrade-path-check latest "$INSTDIR"$ProxyFlag'
      Pop $0
    cupDecide:
    StrCmp $0 "0" cupPatch 0
    StrCmp $0 "1" cupNoPatch 0
    StrCmp $0 "2" cupTooLarge 0
    StrCmp $0 "3" cupNoClient 0
    StrCmp $0 "100" cupNeedRetry 0
    ; Unknown exit code: keep the previous behaviour (just patch).
    Goto cupPatch

  cupPatch:
    StrCpy $UpgradeAction "patch"
    Return

  cupReinstall:
    StrCpy $UpgradeAction "reinstall"
    Return

  cupAbort:
    StrCpy $UpgradeAction "abort"
    Return

  cupNoPatch:
    MessageBox MB_YESNO|MB_ICONEXCLAMATION "$(STR_UPGRADE_NO_PATCH)" IDYES cupReinstall IDNO cupAbort
    Goto cupAbort

  cupNoClient:
    MessageBox MB_YESNO|MB_ICONEXCLAMATION "$(STR_UPGRADE_NO_CLIENT)" IDYES cupReinstall IDNO cupAbort
    Goto cupAbort

  cupTooLarge:
    MessageBox MB_YESNOCANCEL|MB_ICONQUESTION "$(STR_UPGRADE_TOO_LARGE)" IDYES cupReinstall IDNO cupPatch
    Goto cupAbort

  cupNeedRetry:
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(STR_UPGRADE_RETRY)" IDRETRY cupRetry
    Goto cupAbort
FunctionEnd

; Reinstall the client: remove the Data directory, download the full client,
; then patch to the latest version.
Function ReinstallVariant
  DetailPrint "$(STR_DOWNLOADING)"
  RMDir /r "$INSTDIR\Data"
  StrCmp $GamingVPNFlag "1" 0 rvDirectDownload
    ExecWait '"$TEMP\MapleStory.exe" tms --download "$INSTDIR" --allow-insecure --no-gui$ProxyFlag' $0
    Goto rvCheckDownload
  rvDirectDownload:
    ExecWait '"$INSTDIR\cmsdl.exe" tms --download "$INSTDIR"$NoGuiFlag$CloseFlag$ProxyFlag' $0
  rvCheckDownload:
  StrCmp $0 "0" +3
    MessageBox MB_ICONSTOP "$(STR_DOWNLOAD_FAILED)"
    Abort
  DetailPrint "$(STR_PATCHING)"
  StrCmp $GamingVPNFlag "1" 0 rvDirectPatch
    ExecWait '"$TEMP\MapleStory.exe" tms --patch latest "$INSTDIR"$ProxyFlag' $0
    Goto rvCheckPatch
  rvDirectPatch:
    ExecWait '"$INSTDIR\cmsdl.exe" tms --patch latest "$INSTDIR"$NoGuiFlag$CloseFlag$ProxyFlag' $0
  rvCheckPatch:
  StrCmp $0 "0" +3
    MessageBox MB_ICONSTOP "$(STR_PATCH_FAILED)"
    Abort
  Return
FunctionEnd

; ============================================================================
; Manual patch file flow
; ============================================================================

; Check a selected manual patch file name against the installed version.
;   In:  $0 = file name without directory, $1 = current WZ version (e.g. 283)
;   Out: $2 = target version digits (e.g. 284), or "" when the name is not a
;        patch for this client. Accepted names are 00283to<digits>.patch and
;        MaplePatch283to<digits>.patch, with <digits> higher than 283.
Function ValidateManualPatchName
  StrCpy $2 ""

  ; Pad the current version to the 5-digit CDN form (283 -> 00283).
  StrCpy $3 "$1"
  StrLen $4 "$3"
  ${If} $4 < 5
    StrCpy $5 "00000"
    IntOp $6 5 - $4
    StrCpy $5 $5 $6
    StrCpy $3 "$5$3"
  ${EndIf}

  ; 00283to<digits>.patch
  StrLen $4 "$3"
  IntOp $5 $4 + 2
  StrCpy $6 "$0" $5
  StrCmp $6 "$3to" vmpnStrip vmpnMaple

  ; MaplePatch283to<digits>.patch
  vmpnMaple:
  StrLen $4 "$1"
  IntOp $5 $4 + 12
  StrCpy $6 "$0" $5
  StrCmp $6 "MaplePatch$1to" vmpnStrip vmpnDone

  vmpnStrip:
  StrCpy $0 "$0" 1024 $5     ; drop the version prefix
  StrCpy $6 "$0" 6 -6        ; last six characters
  StrCmp $6 ".patch" 0 vmpnDone
  StrCpy $0 "$0" -6          ; drop the ".patch" suffix
  StrCmp $0 "" vmpnDone
  ; Strip leading zeros: the CDN form is 00284, and IntOp would read that as
  ; an (invalid) octal number.
  vmpnZeros:
  StrCpy $6 "$0" 1
  ${If} $6 == "0"
    StrLen $6 "$0"
    ${If} $6 > 1
      StrCpy $0 "$0" 1024 1
      Goto vmpnZeros
    ${EndIf}
  ${EndIf}
  IntOp $6 "$0" + 0          ; non-numeric text parses as 0
  IntOp $7 "$1" + 0
  IntCmp $6 $7 vmpnDone vmpnDone vmpnOk
  vmpnOk:
  StrCpy $2 "$0"
  vmpnDone:
FunctionEnd

; Re-read the installed WZ version into $ManualFromVersion ("" on failure).
Function CheckInstalledWzVersion
  StrCpy $ManualFromVersion ""
  nsExec::ExecToStack '"$INSTDIR\cmsdl.exe" manual --check-wz-version "$INSTDIR"'
  Pop $0
  Pop $1
  StrCmp $0 "0" 0 ciwvDone
  ${StrTrimNewLines} $ManualFromVersion $1
  ciwvDone:
FunctionEnd

; Ask for a manual patch file, apply it (progress is streamed into the details
; pane) and then offer the latest minor patch, or a checksum repair when the
; patch failed. Sets $ManualResult to "ok" or "abort"; the caller aborts the
; installation on the latter.
Function ManualPatchFlow
  StrCpy $ManualResult "abort"
  StrCpy $ManualPatchFile ""

  ; 1. Installed WZ version.
  nsExec::ExecToStack '"$INSTDIR\cmsdl.exe" manual --check-wz-version "$INSTDIR"'
  Pop $0
  Pop $1
  StrCmp $0 "0" 0 mpfNoVersion
  ${StrTrimNewLines} $ManualFromVersion $1
  StrCmp $ManualFromVersion "" mpfNoVersion
  DetailPrint "Installed WZ version: $ManualFromVersion"

  ; 2. Let the user pick the patch file; cancelling aborts the installation.
  mpfSelect:
  nsDialogs::SelectFileDialog open "$INSTDIR" "Patch files (*.patch)|*.patch|All files (*.*)|*.*"
  Pop $ManualPatchFile
  StrCmp $ManualPatchFile "" mpfCancelled
  ${GetFileName} "$ManualPatchFile" $0
  Call ValidateManualPatchName
  StrCpy $ManualToVersion "$2"
  StrCmp $ManualToVersion "" mpfBadName
  DetailPrint "Manual patch: $ManualPatchFile (V$ManualFromVersion -> V$ManualToVersion)"
  Goto mpfApply

  mpfBadName:
  MessageBox MB_ICONEXCLAMATION "$(STR_MANUAL_BAD_FILE)" /SD IDOK
  Goto mpfSelect

  mpfNoVersion:
  MessageBox MB_ICONSTOP "$(STR_MANUAL_NO_VERSION)" /SD IDOK
  Goto mpfAbort

  mpfCancelled:
  Goto mpfAbort

  ; 3. Apply the patch file.
  mpfApply:
  DetailPrint "$(STR_MANUAL_APPLYING)"
  StrCmp $GamingVPNFlag "1" 0 mpfApplyDirect
    nsExec::ExecToLog '"$TEMP\MapleStory.exe" tms --patch-file "$ManualPatchFile" "$INSTDIR" --purge-wz-files --nsis$ProxyFlag'
    Goto mpfApplyDone
  mpfApplyDirect:
    nsExec::ExecToLog '"$INSTDIR\cmsdl.exe" tms --patch-file "$ManualPatchFile" "$INSTDIR" --purge-wz-files --nsis$ProxyFlag'
  mpfApplyDone:
  Pop $0
  StrCmp $0 "0" mpfApplied

  ; 3b. Failure: offer a checksum repair when no major patch is outstanding.
  MessageBox MB_YESNO|MB_ICONEXCLAMATION "$(STR_MANUAL_PATCH_FAILED)" /SD IDNO IDYES mpfRepair
  Goto mpfAbort

  mpfRepair:
  Call CheckInstalledWzVersion
  StrCmp $ManualFromVersion "" mpfAbort
  nsExec::ExecToStack '"$INSTDIR\cmsdl.exe" tms --upgrade-path-check latest "$INSTDIR"$ProxyFlag'
  Pop $0
  Pop $1
  ${StrLoc} $2 "$1" "patches needed:  0 (" ">"
  StrCmp $2 "" mpfRepairNotPossible
  DetailPrint "$(STR_DOWNLOADING)"
  StrCmp $GamingVPNFlag "1" 0 mpfRepairDirect
    nsExec::ExecToLog '"$TEMP\MapleStory.exe" tms --download "$INSTDIR" --allow-insecure --no-gui --nsis$ProxyFlag'
    Goto mpfRepairDone
  mpfRepairDirect:
    nsExec::ExecToLog '"$INSTDIR\cmsdl.exe" tms --download "$INSTDIR" --no-gui --nsis$ProxyFlag'
  mpfRepairDone:
  Pop $0
  StrCmp $0 "0" mpfOk
    MessageBox MB_ICONSTOP "$(STR_DOWNLOAD_FAILED)" /SD IDOK
    Goto mpfAbort

  mpfRepairNotPossible:
  MessageBox MB_ICONSTOP "$(STR_MANUAL_NO_REPAIR)" /SD IDOK
  Goto mpfAbort

  ; 4. Success: offer the latest minor patch (ExePatch.dat).
  mpfApplied:
  MessageBox MB_YESNO|MB_ICONQUESTION "$(STR_MANUAL_MINOR_PROMPT)" /SD IDNO IDYES mpfMinor
  Goto mpfOk

  mpfMinor:
  Call CheckInstalledWzVersion
  StrCmp $ManualFromVersion "" mpfOk
  nsExec::ExecToStack '"$INSTDIR\cmsdl.exe" tms --upgrade-path-check $ManualFromVersion "$INSTDIR"$ProxyFlag'
  Pop $0
  Pop $1
  ${StrLoc} $2 "$1" "patches needed:  0 (" ">"
  StrCmp $2 "" mpfMinorSkip
  DetailPrint "$(STR_PATCHING)"
  StrCmp $GamingVPNFlag "1" 0 mpfMinorDirect
    nsExec::ExecToLog '"$TEMP\MapleStory.exe" tms --patch "$ManualFromVersion" "$INSTDIR" --no-gui --nsis$ProxyFlag'
    Goto mpfMinorDone
  mpfMinorDirect:
    nsExec::ExecToLog '"$INSTDIR\cmsdl.exe" tms --patch "$ManualFromVersion" "$INSTDIR" --no-gui --nsis$ProxyFlag'
  mpfMinorDone:
  Pop $0
  StrCmp $0 "0" mpfOk
    MessageBox MB_ICONSTOP "$(STR_MANUAL_MINOR_FAILED)" /SD IDOK
  Goto mpfOk

  mpfMinorSkip:
  DetailPrint "The client still needs further patch files; use the update mode to continue."

  mpfAbort:
  Return

  mpfOk:
  StrCpy $ManualResult "ok"
FunctionEnd

; ============================================================================
; Installer Section
; ============================================================================

Section "Install"
  ; Record the detected Windows build in the details log for troubleshooting.
  DetailPrint "Windows build: $WinBuildFull"

  ; 360 Total Security is known to corrupt or quarantine game files while
  ; downloading or patching. Ask the user to close it first, and abort the
  ; installation if they cannot. Only install and update modes are affected.
  StrCmp $InstallMode "1" doQihooCheck
  StrCmp $InstallMode "2" doQihooCheck
  Goto qihooOk
  doQihooCheck:
    Call CheckQihoo360
  qihooOk:

  StrCmp $InstallMode "1" doVanguardCheck
  StrCmp $InstallMode "2" doVanguardCheck
  Goto vanguardOk
  doVanguardCheck:
    Call CheckRiotVanguard
  vanguardOk:

  Call CheckInstallDirWritable

  SetOutPath "$INSTDIR"

  ; Branch on operation mode
  StrCmp $InstallMode "2" modeUpdate
  StrCmp $InstallMode "3" modeUpdateCMSDL
  StrCmp $InstallMode "4" modeMSVC
  StrCmp $InstallMode "5" modeFixLogin
  Goto modeInstall

  ; ----------------------------------------------------------------------
  ; INSTALL MODE
  ; ----------------------------------------------------------------------
  modeInstall:
    ; Extract cmsdl.exe
    File "..\target\release\cmsdl.exe"

    ; Install the MSVC runtime first if cmsdl.exe cannot start without it.
    Call EnsureCmsdlRuntime

    ; Registry + uninstaller.  Skip in portable mode.
    StrCmp $PortableFlag "1" +2
      Call WriteRegInfo

    ; When Gaming VPN Mode is enabled, copy cmsdl.exe to $TEMP as
    ; MapleStory.exe so that gaming VPN / accelerator software can
    ; detect and route the process by its executable name.
    StrCmp $GamingVPNFlag "1" 0 vpnDone
      CopyFiles /SILENT "$INSTDIR\cmsdl.exe" "$TEMP\MapleStory.exe"
    vpnDone:

    ; Warn if the connection is metered before starting the download.
    StrCmp $GamingVPNFlag "1" 0 +3
      ExecWait '"$TEMP\MapleStory.exe" is_metered' $0
      Goto +2
    ExecWait '"$INSTDIR\cmsdl.exe" is_metered' $0
    StrCmp $0 "1" 0 +3
      MessageBox MB_YESNO|MB_ICONEXCLAMATION "$(STR_METERED_WARNING)" IDYES +2
      Abort

    ; Execute download command. ExecWait gives cmsdl.exe a real console
    ; window where its indicatif progress bars can render.
    DetailPrint "$(STR_DOWNLOADING)"
    StrCmp $GamingVPNFlag "1" 0 +3
      ExecWait '"$TEMP\MapleStory.exe" $DownloadRegion --download "$INSTDIR" --allow-insecure --purge-wz-files --no-gui$ProxyFlag' $0
      Goto checkDownloadResult
    ExecWait '"$INSTDIR\cmsdl.exe" $DownloadRegion --download "$INSTDIR" --purge-wz-files$NoGuiFlag$CloseFlag$ProxyFlag' $0
    checkDownloadResult:
    StrCmp $0 "0" makeShortcuts
      MessageBox MB_ICONSTOP "$(STR_DOWNLOAD_FAILED)"
      Abort

  ; ----------------------------------------------------------------------
  ; UPDATE (PATCH) MODE
  ; ----------------------------------------------------------------------
  modeUpdate:
    ; Extract cmsdl.exe. Do NOT write registry or uninstaller - patching
    ; only updates the existing game installation.
    File "..\target\release\cmsdl.exe"

    ; Install the MSVC runtime first if cmsdl.exe cannot start without it.
    Call EnsureCmsdlRuntime

    ; When Gaming VPN Mode is enabled, copy cmsdl.exe to $TEMP as
    ; MapleStory.exe so that gaming VPN / accelerator software can
    ; detect and route the process by its executable name.
    StrCmp $GamingVPNFlag "1" 0 updVpnDone
      CopyFiles /SILENT "$INSTDIR\cmsdl.exe" "$TEMP\MapleStory.exe"
    updVpnDone:

    ; Warn if the connection is metered.
    StrCmp $GamingVPNFlag "1" 0 +3
      ExecWait '"$TEMP\MapleStory.exe" is_metered' $0
      Goto +2
    ExecWait '"$INSTDIR\cmsdl.exe" is_metered' $0
    StrCmp $0 "1" 0 +3
      MessageBox MB_YESNO|MB_ICONEXCLAMATION "$(STR_METERED_WARNING)" IDYES +2
      Abort

    ; Manual patch file mode: apply the user-supplied patch and skip the
    ; normal upgrade-path handling.
    StrCmp $ManualPatchFlag "1" 0 updNormal
      Call ManualPatchFlow
      StrCmp $ManualResult "ok" updManualOk
        Abort
      updManualOk:
      Goto sectionDone
    updNormal:

    ; Execute patch command. In GUI mode the upgrade path is checked first so
    ; an un-patchable or oversized update can offer a full reinstallation.
    StrCmp $NoGuiFlag "" 0 updPatch
    Call CheckUpgradePath
    StrCmp $UpgradeAction "abort" 0 updNotAbort
      Abort
    updNotAbort:
    StrCmp $UpgradeAction "reinstall" 0 updPatch
      Call ReinstallVariant
      Goto sectionDone
    updPatch:
    DetailPrint "$(STR_PATCHING)"
    StrCmp $GamingVPNFlag "1" 0 +3
      ExecWait '"$TEMP\MapleStory.exe" tms --patch latest "$INSTDIR" --purge-wz-files$NoGuiFlag$CloseFlag$ProxyFlag' $0
      Goto checkPatchResult
    ExecWait '"$INSTDIR\cmsdl.exe" tms --patch latest "$INSTDIR" --purge-wz-files$NoGuiFlag$CloseFlag$ProxyFlag' $0
    checkPatchResult:
    StrCmp $0 "0" sectionDone
      MessageBox MB_ICONSTOP "$(STR_PATCH_FAILED)"
      Abort

  ; ----------------------------------------------------------------------
  ; UPDATE CMSDL MODE
  ; ----------------------------------------------------------------------
  modeUpdateCMSDL:
    ; Only replace cmsdl.exe. Do not update registry or write an uninstaller.
    File "..\target\release\cmsdl.exe"
    Goto sectionDone

  ; ----------------------------------------------------------------------
  ; MSVC MODE
  ; ----------------------------------------------------------------------
  modeMSVC:
    Call InstallMsvcRuntime
    StrCmp $0 "0" sectionDone
      MessageBox MB_ICONSTOP "$(STR_MSVC_FAILED)"
      Abort

  ; ----------------------------------------------------------------------
  ; FIX LOGIN MODE (network reset)
  ; ----------------------------------------------------------------------
  modeFixLogin:
    ; Warn that the connection drops briefly. Default answer is No.
    MessageBox MB_YESNO|MB_ICONEXCLAMATION "$(STR_FIX_LOGIN_WARNING)" /SD IDNO IDYES fixLoginGo
    Goto sectionDone

  fixLoginGo:
    SetOutPath "$TEMP"
    File "..\nsis\reset_network.ps1"
    ; Elevated through UAC. If the user denies the prompt, ExecWait returns
    ; a non-zero code and we report the failure below.
    ${DisableX64FSRedirection}
    ExecWait 'powershell.exe -ExecutionPolicy Bypass -Command "Start-Process powershell -Verb RunAs -Wait -ArgumentList @(\"-NoProfile\",\"-ExecutionPolicy\",\"Bypass\",\"-File\",\"$TEMP\reset_network.ps1\")' $0
    ${EnableX64FSRedirection}
    StrCmp $0 "0" fixLoginOk
      MessageBox MB_ICONSTOP "$(STR_FIX_LOGIN_FAILED)"
      Goto sectionDone
    fixLoginOk:
      MessageBox MB_ICONINFORMATION "$(STR_FIX_LOGIN_OK)"
    Goto sectionDone

  ; ----------------------------------------------------------------------
  ; SHARED: shortcuts
  ; ----------------------------------------------------------------------
  makeShortcuts:
    ; Choose the shortcut icon: prefer the game's MapleStory.exe (first icon)
    ; if it exists under mxd, otherwise fall back to cmsdl.exe.

    ; Create Start Menu folder
    CreateDirectory "$SMPROGRAMS\$(STR_PRODUCT_NAME)"

    ; Create Desktop shortcut
    CreateShortcut "$DESKTOP\$(STR_PRODUCT_NAME).lnk" "$INSTDIR\MapleStory.exe" 0

    ; Create Start Menu shortcuts
    CreateShortcut "$SMPROGRAMS\$(STR_PRODUCT_NAME)\$(STR_PRODUCT_NAME).lnk" "$INSTDIR\MapleStory.exe" 0
    ; Skip uninstaller shortcut in portable mode (no uninstaller was created).
    StrCmp $PortableFlag "1" +2
      CreateShortcut "$SMPROGRAMS\$(STR_PRODUCT_NAME)\Uninstall.lnk" "$INSTDIR\Uninstall.exe"

  sectionDone:
  ; Point the official (Gamania) launcher's registry at this installation so it
  ; launches the correct executable. Only install (1) and update (2) modes
  ; touch the game client; the other modes never produce MapleStory.exe.
  StrCmp $InstallMode "1" sdoWriteOfficial
  StrCmp $InstallMode "2" sdoWriteOfficial
  Goto sdoWriteOfficialEnd
  sdoWriteOfficial:
    IfFileExists "$INSTDIR\MapleStory.exe" 0 sdoWriteOfficialEnd
      WriteRegStr HKCU "${OFFICIAL_REG_KEY}" "Path" "$INSTDIR\MapleStory.exe"
  sdoWriteOfficialEnd:

SectionEnd

; ============================================================================
; Launch Game Prompt
; ============================================================================

Function .onInstSuccess
  StrCmp $InstallMode "2" done
  StrCmp $InstallMode "3" done
  StrCmp $InstallMode "4" done
  StrCmp $InstallMode "5" done
  MessageBox MB_YESNO|MB_ICONQUESTION "$(STR_LAUNCH_PROMPT)" /SD IDYES IDNO done
  ExecShell "open" "$INSTDIR\MapleStory.exe"
  done:
FunctionEnd

; ============================================================================
; Uninstaller Section
; ============================================================================

Section "Uninstall"
  ; Read the localized product name stored at install time so we can find
  ; the shortcuts that were actually created.
  ReadRegStr $0 HKCU "Software\${REG_KEY}" "ProductName"
  StrCmp $0 "" 0 +2
    StrCpy $0 "${PRODUCT_NAME}"

  ; Remove shortcuts
  Delete "$DESKTOP\$0.lnk"
  RMDir /r "$SMPROGRAMS\$0"

  ; Remove entire installation directory
  RMDir /r "$INSTDIR"

  ; Remove registry entries
  DeleteRegKey HKCU "Software\${REG_KEY}"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${REG_KEY}"

SectionEnd
