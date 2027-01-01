# Windows developer setup. Dependencies are installed only on explicit request.
[CmdletBinding()]
param(
    [switch]$InstallPrerequisites,
    [switch]$BuildOnly,
    [switch]$CheckOnly
)
$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT' -or -not [Environment]::Is64BitProcess -or $env:PROCESSOR_ARCHITECTURE -ne 'AMD64') {
    throw 'Use 64-bit PowerShell on x64 Windows 10 or later.'
}
$x86 = [Environment]::GetFolderPath('ProgramFilesX86')

function Install-PellucidDependency([string]$Id, [string]$Options) {
    if (-not (Get-Command winget.exe -ErrorAction SilentlyContinue)) {
        throw 'Install App Installer from Microsoft Store or follow docs/installation.md.'
    }
    $arguments = @('install', '--source', 'winget', '--exact', '--id', $Id)
    if ($Options) { $arguments += @('--override', $Options) }
    & winget.exe @arguments
    if ($LASTEXITCODE) { throw "WinGet could not install $Id. See docs/installation.md." }
}

function Test-PellucidCpp {
    $finder = Join-Path $x86 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (-not (Test-Path -LiteralPath $finder)) { return $false }
    $vc = & $finder -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    $sdk = Join-Path $x86 'Windows Kits\10\Lib\*\um\x64\kernel32.lib'
    return ($vc -and (Test-Path -Path $sdk))
}

function Test-PellucidRuntime {
    # Default locations of Evergreen WebView2. The browser also supports custom installations.
    foreach ($root in @($x86, $env:ProgramFiles, $env:LOCALAPPDATA)) {
        if (Test-Path -Path (Join-Path $root 'Microsoft\EdgeWebView\Application\*\msedgewebview2.exe')) { return $true }
    }
    return $false
}

Push-Location -LiteralPath $PSScriptRoot
try {
    if ($InstallPrerequisites) {
        if (-not (Test-PellucidCpp)) {
            Install-PellucidDependency 'Microsoft.VisualStudio.2022.BuildTools' '--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended'
        }
        if (-not (Get-Command cargo.exe -ErrorAction SilentlyContinue)) {
            Install-PellucidDependency 'Rustlang.Rustup'
            $env:PATH += ";$HOME\.cargo\bin"
        }
        if (-not (Test-PellucidRuntime)) { Install-PellucidDependency 'Microsoft.EdgeWebView2Runtime' }
    }

    $missing = @()
    if (-not (Test-PellucidCpp)) { $missing += 'MSVC x64 and the Windows SDK' }
    if (-not (Get-Command cargo.exe -ErrorAction SilentlyContinue) -or -not (Get-Command rustc.exe -ErrorAction SilentlyContinue)) {
        $missing += 'Rust and Cargo'
    } else {
        $version = rustc.exe -vV
        if ($LASTEXITCODE -or $version -notcontains 'host: x86_64-pc-windows-msvc' -or
            ($version -join ' ') -notmatch 'release: (\d+\.\d+\.\d+)' -or [version]$Matches[1] -lt [version]'1.91.0') {
            $missing += 'Rust 1.91+ (stable-x86_64-pc-windows-msvc)'
        }
    }
    if ($missing.Count) {
        throw "Missing $($missing -join ', '). Run .\setup.ps1 -InstallPrerequisites or see docs/installation.md."
    }
    if (-not (Test-PellucidRuntime)) {
        Write-Warning 'WebView2 was not found in the default locations. Install it to run Pellucid. See docs/installation.md.'
    }
    if ($CheckOnly) { Write-Host 'Build prerequisites found.'; return }

    cargo.exe build --release --locked -p pellucid
    if ($LASTEXITCODE) { throw 'Cargo build failed.' }
    $metadata = cargo.exe metadata --no-deps --format-version 1 --locked
    if ($LASTEXITCODE) { throw 'Cargo metadata failed.' }
    $exe = Join-Path ($metadata | ConvertFrom-Json).target_directory 'release\pellucid.exe'
    if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw "Missing executable: $exe" }
    Write-Host "Built $exe"
    if (-not $BuildOnly) {
        $profileDir = Join-Path $env:LOCALAPPDATA 'Pellucid-Development\Profile'
        Write-Host "Development profile: $profileDir"
        Start-Process -FilePath $exe -ArgumentList @('--data-dir', ('"{0}"' -f $profileDir))
    }
} finally {
    Pop-Location
}
