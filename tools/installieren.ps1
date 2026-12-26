# Baut Pellucid und richtet es für diesen Benutzer ein. Zum Aktualisieren einfach noch einmal starten.
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot
$ziel = Join-Path $env:LOCALAPPDATA 'Programs\Pellucid'
$exe = Join-Path $ziel 'pellucid.exe'
if (Get-Process pellucid -ErrorAction SilentlyContinue | Where-Object Path -eq $exe) { throw 'Pellucid läuft noch. Bitte zuerst beenden.' }
Push-Location $repo
try {
    cargo build --release --locked
    if ($LASTEXITCODE) { throw 'Der Bau ist fehlgeschlagen.' }
    $bau = (cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory
} finally { Pop-Location }
New-Item -ItemType Directory -Force $ziel | Out-Null
Copy-Item (Join-Path $bau 'release\pellucid.exe') $exe -Force
Copy-Item (Join-Path $repo 'LICENSE') $ziel -Force
foreach ($text in 'NOTICE', 'LICENSE-GPL-3.0.txt', 'LICENSE-CC-BY-SA-3.0.txt') { Copy-Item (Join-Path $repo "assets\lists\$text") $ziel -Force }
$link = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path ([Environment]::GetFolderPath('Programs')) 'Pellucid.lnk'))
$link.TargetPath = $exe
$link.WorkingDirectory = $ziel
$link.Description = 'Pellucid'
$link.Save()
"Fertig: $exe, Eintrag im Startmenü angelegt."
