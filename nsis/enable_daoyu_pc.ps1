# Enable the Daoyu PC app by pointing its login guard at cmsdl.exe.
# Usage: powershell -ExecutionPolicy Bypass -File enable_daoyu_pc.ps1 -InstallDir "C:\MapleStory"
# Must run elevated (writes to HKLM). Equivalent to reference/daoyuGuardFix.reg,
# with MainProg set to <InstallDir>\cmsdl.exe.
param(
    # Remaining arguments are joined so an unquoted path containing spaces still works.
    [Parameter(Mandatory=$true, ValueFromRemainingArguments=$true)]
    [string[]]$InstallDir
)
$ErrorActionPreference = "Stop"
try {
    $Dir = ($InstallDir -join ' ').Trim().Trim('"').TrimEnd('\')
    $MainProg = Join-Path $Dir 'cmsdl.exe'
    $Key = 'HKLM:\SOFTWARE\WOW6432Node\daoyu\loginguard'
    New-Item -Path $Key -Force | Out-Null
    New-ItemProperty -Path $Key -Name 'MainProg' -Value $MainProg -PropertyType String -Force | Out-Null
    exit 0
}
catch {
    Write-Host "Failed to enable Daoyu PC app: $_"
    exit 1
}
