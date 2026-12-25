# Check whether the Visual C++ v14 (2015-2026) Redistributable x64 meets the minimum version
# and %SystemRoot%\System32\vcruntime140.dll has a valid Microsoft signature.
# Usage: powershell -ExecutionPolicy Bypass -File update_vcredist.ps1 [-MinimumVersion 14.50.0]
# Exit codes: 0 = all checks pass, 1 = runtime missing or DLL missing/not validly signed,
#             2 = runtime version is older than the minimum.

param(
    [version]$MinimumVersion = [version]'14.50.0'
)

$RegKey = 'HKLM:\SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64'

$installed = $null
if (Test-Path $RegKey) {
    $props = Get-ItemProperty $RegKey
    if ($props.Installed -eq 1 -and $props.Version) {
        # Registry value looks like "v14.50.35719.00"; drop the "v" and the trailing ".00".
        $raw = ($props.Version -replace '^v', '') -replace '\.00$', ''
        try { $installed = [version]$raw } catch { }
    }
}

if (-not $installed) {
    Write-Host "VC++ v14 x64 runtime is not installed."
    exit 1
}

Write-Host "Installed VC++ v14 x64 runtime: $installed (minimum $MinimumVersion)"
if ($installed -lt $MinimumVersion) { exit 2 }

# The DLL itself must exist and carry a valid Microsoft signature.
$dll = Join-Path $env:SystemRoot 'System32\vcruntime140.dll'
if (-not (Test-Path $dll)) {
    Write-Host "$dll not found."
    exit 1
}
$sig = Get-AuthenticodeSignature $dll
if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch '(^|, )(CN|O)=Microsoft Corporation(,|$)') {
    Write-Host "$dll does not have a valid Microsoft signature (status: $($sig.Status))."
    exit 1
}
Write-Host "$dll has a valid Microsoft signature."
exit 0
