# Prepare a WinGet community manifest locally. No upload or installation.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version,
    [Parameter(Mandatory)][string]$Archive,
    [string]$OutputRoot = (Join-Path $PSScriptRoot '..\target\winget'),
    [switch]$Validate
)
$ErrorActionPreference = 'Stop'
$id = 'clemensjl.Pellucid.Portable'
$archivePath = (Resolve-Path -LiteralPath $Archive).Path
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead($archivePath)
try {
    if (-not $zip.GetEntry('pellucid-portable.exe')) { throw 'Expected pellucid-portable.exe at the archive root.' }
} finally { $zip.Dispose() }
$digest = (Get-FileHash -LiteralPath $archivePath -Algorithm SHA256).Hash
$url = "https://github.com/clemensjl/pellucid/releases/download/v$Version/pellucid-portable.zip"
$dir = Join-Path $OutputRoot "manifests\c\clemensjl\Pellucid\Portable\$Version"
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$dir = (Resolve-Path -LiteralPath $dir).Path
$header = "PackageIdentifier: $id" + [Environment]::NewLine + "PackageVersion: $Version"
$encoding = New-Object Text.UTF8Encoding $false
[IO.File]::WriteAllText((Join-Path $dir "$id.yaml"), @"
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.version.1.9.0.schema.json
$header
DefaultLocale: en-US
ManifestType: version
ManifestVersion: 1.9.0
"@, $encoding)
[IO.File]::WriteAllText((Join-Path $dir "$id.locale.en-US.yaml"), @"
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.defaultLocale.1.9.0.schema.json
$header
PackageLocale: en-US
Publisher: clemensjl
PublisherUrl: https://github.com/clemensjl
PackageName: Pellucid Portable
PackageUrl: https://github.com/clemensjl/pellucid
License: MPL-2.0
LicenseUrl: https://github.com/clemensjl/pellucid/blob/v$Version/LICENSE
ShortDescription: Windows browser with ad blocking, tab groups and a PDF editor.
ReleaseNotesUrl: https://github.com/clemensjl/pellucid/releases/tag/v$Version
ManifestType: defaultLocale
ManifestVersion: 1.9.0
"@, $encoding)
[IO.File]::WriteAllText((Join-Path $dir "$id.installer.yaml"), @"
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.installer.1.9.0.schema.json
$header
InstallerType: zip
NestedInstallerType: portable
NestedInstallerFiles:
- RelativeFilePath: pellucid-portable.exe
  PortableCommandAlias: pellucid-portable
Dependencies:
  PackageDependencies:
  - PackageIdentifier: Microsoft.EdgeWebView2Runtime
Installers:
- Architecture: x64
  InstallerUrl: $url
  InstallerSha256: $digest
ManifestType: installer
ManifestVersion: 1.9.0
"@, $encoding)
Write-Host "Prepared local manifests in $dir"
if ($Validate) {
    winget.exe validate --manifest $dir
    if ($LASTEXITCODE) { throw 'WinGet manifest validation failed.' }
}
