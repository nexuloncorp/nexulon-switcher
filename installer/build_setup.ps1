# Build "Nexulon Switcher Setup.exe": a branded wrapper around the MSI.
#
#   powershell -ExecutionPolicy Bypass -File installer\build_setup.ps1
#
# The release stays one executable. The MSI is built under installer\payload,
# embedded as a resource, and launched by Windows Installer, so Apps & Features
# keeps a single entry and the MSI's same-version major-upgrade table continues
# to work when a release is rebuilt without a version bump.

param(
    [string]$WixDir = $env:WIX314,
    [string]$Output = ""
)

$ErrorActionPreference = "Stop"

$installer = $PSScriptRoot
$root = Split-Path -Parent $installer
if (-not $Output) {
    $Output = Join-Path $root "Nexulon Switcher Setup.exe"
}

# csc.exe ships with the .NET Framework that every supported Windows has.
$csc = Join-Path $env:WINDIR "Microsoft.NET\Framework64\v4.0.30319\csc.exe"
if (-not (Test-Path $csc)) {
    $csc = Join-Path $env:WINDIR "Microsoft.NET\Framework\v4.0.30319\csc.exe"
}
if (-not (Test-Path $csc)) {
    throw "The .NET Framework C# compiler (csc.exe) was not found."
}

$msi = Join-Path $installer "payload\Nexulon Switcher Setup.msi"
& (Join-Path $installer "build_msi.ps1") -WixDir $WixDir -Output $msi
if (-not (Test-Path $msi)) {
    throw "The MSI was not built: $msi"
}

# Keep the setup executable's file version in step with the app.
$cargo = Get-Content (Join-Path $root "Cargo.toml") -Raw
$version = [regex]::Match($cargo, '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
if (-not $version) {
    throw "Could not read the package version from Cargo.toml."
}

$versionFile = Join-Path $installer "payload\SetupVersion.cs"
@"
using System.Reflection;

[assembly: AssemblyTitle("Nexulon Switcher Setup")]
[assembly: AssemblyDescription("Installer for Nexulon Switcher")]
[assembly: AssemblyCompany("Nexulon Corp")]
[assembly: AssemblyProduct("Nexulon Switcher")]
[assembly: AssemblyCopyright("Copyright (C) 2026 Nexulon Corp. All rights reserved.")]
[assembly: AssemblyVersion("$version.0")]
[assembly: AssemblyFileVersion("$version.0")]
[assembly: AssemblyInformationalVersion("$version")]
"@ | Set-Content -Path $versionFile -Encoding UTF8

# csc's /resource switch is happiest with a space-free payload name.
$payload = Join-Path $installer "payload\setup.msi"
Copy-Item $msi $payload -Force

Push-Location $installer
try {
    & $csc /nologo /target:winexe /platform:anycpu /optimize+ `
        /win32icon:"..\assets\nexulon.ico" `
        /win32manifest:"setup.manifest" `
        /r:System.Windows.Forms.dll `
        /resource:payload\setup.msi,NexulonSwitcher.msi `
        /out:"$Output" `
        "Setup.cs" "payload\SetupVersion.cs"
    if ($LASTEXITCODE -ne 0) { throw "csc failed ($LASTEXITCODE)" }
} finally {
    Pop-Location
}

Get-Item $Output | ForEach-Object { "built {0} ({1:N0} bytes)" -f $_.FullName, $_.Length }
