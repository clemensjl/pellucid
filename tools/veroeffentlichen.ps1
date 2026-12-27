# Baut ein Release, unterschreibt das Manifest und lädt beides zu GitHub. Ablauf: docs/update.md
param(
    # Kurztext der Neuerungen, je Zeile ein Punkt
    [Parameter(Mandatory)][string]$Neu,
    [Parameter(Mandatory)][string]$New,
    # Älteste Version, die direkt wechseln kann
    [string]$Aelteste = '0.1.0',
    # Gleich öffentlich statt als Entwurf
    [switch]$Fertig,
    # Nichts hochladen, nur bauen, unterschreiben und prüfen
    [switch]$NurBauen,
    # Privater Schlüssel für die Unterschrift. Er liegt außerhalb des Projekts und verlässt diesen PC nie.
    [string]$Schluessel = $env:PELLUCID_SIGNING_KEY
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot
$github = 'clemensjl/pellucid'
$openssl = @((Get-Command openssl -ErrorAction SilentlyContinue).Source, "$env:ProgramFiles\Git\mingw64\bin\openssl.exe") | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $openssl) { throw 'openssl fehlt. Es kommt mit Git für Windows.' }
if (-not $Schluessel) { throw 'Der Ort des privaten Schlüssels fehlt: -Schluessel oder die Umgebungsvariable PELLUCID_SIGNING_KEY.' }
if (-not (Test-Path $Schluessel -PathType Leaf)) { throw "Der private Schlüssel fehlt: $Schluessel" }
$Schluessel = (Resolve-Path $Schluessel).Path
# Gleich bekommt auch der Ordner neue Rechte. Darum muss er allein dem Schlüssel gehören, nie etwa das Benutzerverzeichnis sein.
$daneben = @(Get-ChildItem (Split-Path $Schluessel) -Force)
if ($daneben.Count -gt 5 -or ($daneben | Where-Object PSIsContainer)) { throw "Der Schlüssel braucht einen eigenen Ordner ohne anderes darin: $(Split-Path $Schluessel)" }
# Andere Programme können hier Rechte eintragen. Lesen darf nur dieser Benutzer.
foreach ($ort in (Split-Path $Schluessel), $Schluessel) {
    $erbe = if (Test-Path $ort -PathType Container) { '(OI)(CI)F' } else { 'F' }
    icacls $ort /reset /q | Out-Null
    icacls $ort /inheritance:r /grant:r "${env:USERDOMAIN}\${env:USERNAME}:$erbe" /q | Out-Null
    if ($LASTEXITCODE) { throw "Die Rechte lassen sich nicht setzen: $ort" }
}

function Invoke-Step($was, [scriptblock]$befehl) {
    Write-Host "== $was"
    # Fehlermeldungen von cargo und gh sind kein Abbruch, nur ihr Ergebnis zählt.
    $ErrorActionPreference = 'Continue'
    & $befehl
    if ($LASTEXITCODE) { throw "$was ist fehlgeschlagen." }
}
function Get-Hex([byte[]]$bytes) { -join ($bytes | ForEach-Object { $_.ToString('x2') }) }
# Prüft einen Ordner mit dem Code und dem Schlüssel des Browsers.
function Test-Release($was, $ordner) {
    $env:PELLUCID_RELEASE_DIR = $ordner
    try { Invoke-Step $was { cargo test -p pellucid --locked --quiet -- --ignored --exact update::manifest::tests::published } }
    finally { Remove-Item Env:PELLUCID_RELEASE_DIR }
}

Push-Location $repo
$geheim = Join-Path $env:TEMP "pellucid-release-$PID"
try {
    $daten = cargo metadata --format-version 1 --no-deps | ConvertFrom-Json
    $version = ($daten.packages | Where-Object name -eq 'pellucid').version
    $tag = "v$version"
    $aus = Join-Path $daten.target_directory "ausgabe\$tag"
    if (-not $NurBauen) {
        if (git status --porcelain) { throw 'Es gibt nicht committete Änderungen.' }
        git fetch --quiet origin
        if (-not (git branch -r --contains HEAD)) { throw 'Der aktuelle Stand ist noch nicht gepusht.' }
        $da = gh release list --repo $github --limit 200 --json tagName --jq '.[].tagName'
        if ($LASTEXITCODE) { throw 'GitHub antwortet nicht oder gh ist nicht angemeldet.' }
        if ($da -contains $tag) { throw "$tag gibt es schon. Zuerst die Version in crates/app/Cargo.toml erhöhen." }
    }

    Invoke-Step 'Tests' { cargo test --workspace --locked --quiet }
    Invoke-Step 'Release-Bau' { cargo build --release --locked -p pellucid }

    if (Test-Path $aus) { Remove-Item $aus -Recurse -Force }
    New-Item -ItemType Directory -Force $aus, $geheim | Out-Null
    $exe = Join-Path $aus 'pellucid.exe'
    Copy-Item (Join-Path $daten.target_directory 'release\pellucid.exe') $exe
    $inhalt = [ordered]@{
        version = $version; oldest = $Aelteste; size = (Get-Item $exe).Length
        sha256 = (Get-FileHash $exe -Algorithm SHA256).Hash.ToLower(); notes = [ordered]@{ de = $Neu; en = $New }
    } | ConvertTo-Json -Compress

    # Der private Schlüssel geht nur an openssl, nie durch dieses Skript.
    $nachricht = Join-Path $geheim 'nachricht'; $unterschrift = Join-Path $geheim 'unterschrift'
    [IO.File]::WriteAllText($nachricht, "pellucid-update-1`n$inhalt", (New-Object Text.UTF8Encoding $false))
    Invoke-Step 'Unterschreiben' { & $openssl pkeyutl -sign -inkey $Schluessel -rawin -in $nachricht -out $unterschrift }
    $umschlag = @{ signed = $inhalt; signature = Get-Hex ([IO.File]::ReadAllBytes($unterschrift)) } | ConvertTo-Json -Compress
    [IO.File]::WriteAllText((Join-Path $aus 'update.json'), $umschlag, (New-Object Text.UTF8Encoding $false))
    Test-Release 'Prüfung vor dem Hochladen' $aus
    if ($NurBauen) { "Fertig, nichts hochgeladen: $aus"; return }

    $text = Join-Path $geheim 'text.md'
    [IO.File]::WriteAllText($text, @"
$Neu

**Installieren:** ``pellucid.exe`` laden und starten. Die Datei ist nicht mit einem gekauften Zertifikat signiert, darum zeigt Windows wahrscheinlich „Der Computer wurde durch Windows geschützt“. Dann **Weitere Informationen** und **Trotzdem ausführen**. Wer Pellucid schon eingerichtet hat, bekommt das Update von selbst angeboten.

---

$New

**Install:** download and start ``pellucid.exe``. The file is not signed with a paid certificate, so Windows will probably show “Windows protected your PC”. Choose **More info**, then **Run anyway**. If Pellucid is already set up, it offers the update by itself.

SHA-256: ``$((Get-FileHash $exe -Algorithm SHA256).Hash.ToLower())``
"@, (New-Object Text.UTF8Encoding $false))
    $commit = git rev-parse HEAD
    $art = if ($Fertig) { '--latest' } else { '--draft' }
    Invoke-Step 'Hochladen' { gh release create $tag $exe (Join-Path $aus 'update.json') --repo $github --target $commit --title "Pellucid $version" --notes-file $text $art }

    # Gegenprobe mit dem, was wirklich bei GitHub liegt. Einen Entwurf sieht nur gh.
    $probe = Join-Path $geheim 'probe'
    New-Item -ItemType Directory $probe | Out-Null
    if ($Fertig) {
        $basis = "https://github.com/$github/releases"
        Invoke-Step 'Herunterladen wie der Browser' {
            curl.exe --fail --silent --show-error --location --retry 5 --retry-all-errors --proto '=https' -o (Join-Path $probe 'update.json') "$basis/latest/download/update.json"
            if (-not $LASTEXITCODE) { curl.exe --fail --silent --show-error --location --retry 5 --retry-all-errors --proto '=https' -o (Join-Path $probe 'pellucid.exe') "$basis/download/$tag/pellucid.exe" }
        }
    } else {
        Invoke-Step 'Herunterladen aus dem Entwurf' { gh release download $tag --repo $github --dir $probe }
    }
    Test-Release 'Gegenprobe' $probe
    if ($Fertig) { "Pellucid $version ist veröffentlicht: https://github.com/$github/releases/tag/$tag" }
    else { "Entwurf $tag liegt bei GitHub. Freigeben: gh release edit $tag --repo $github --draft=false --latest" }
} finally {
    Pop-Location
    if (Test-Path $geheim) { Remove-Item $geheim -Recurse -Force }
}
