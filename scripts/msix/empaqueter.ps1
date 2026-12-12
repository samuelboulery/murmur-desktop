# Fabrique le paquet MSIX de klythi pour le Microsoft Store, à partir d'une
# construction déjà faite (`pnpm tauri build`), sans le signer : Microsoft
# signe après la certification. Pour l'essayer hors du Store, voir BUILD.md.
#
#   pwsh scripts/msix/empaqueter.ps1 -Arch x64 -Name <Name> -Publisher <CN=...> `
#     -PublisherDisplayName <nom affiché> [-Sortie dossier]
#
# Le paquet contient ce que l'installeur NSIS pose : klythi.exe, les DLL de
# src-tauri/transcribe-libs à côté de lui, et src-tauri/resources.
param(
  [Parameter(Mandatory)][ValidateSet('x64', 'arm64')][string]$Arch,
  [Parameter(Mandatory)][string]$Name,
  [Parameter(Mandatory)][string]$Publisher,
  [Parameter(Mandatory)][string]$PublisherDisplayName,
  [string]$Sortie = 'src-tauri/target/release/bundle/msix'
)
$ErrorActionPreference = 'Stop'
$racine = Resolve-Path (Join-Path $PSScriptRoot '..\..')
Set-Location $racine

# La version du Store : a.b.c.0, a >= 1, le quatrième segment reste à 0.
$version = (Get-Content src-tauri/tauri.conf.json -Raw | ConvertFrom-Json).version
if ($version -notmatch '^([1-9]\d*)\.(\d+)\.(\d+)$') {
  throw "version $version refusée par le Store : attendu a.b.c avec a >= 1"
}
$version = "$version.0"

$exe = 'src-tauri/target/release/klythi.exe'
if (-not (Test-Path $exe)) { throw "$exe manque : lancer d'abord pnpm tauri build" }

$tas = Join-Path $Sortie "tas-$Arch"
if (Test-Path $tas) { Remove-Item $tas -Recurse -Force }
New-Item -ItemType Directory -Force (Join-Path $tas 'Assets') | Out-Null

Copy-Item $exe $tas
if (Test-Path src-tauri/transcribe-libs) {
  Copy-Item src-tauri/transcribe-libs/* $tas -Recurse
}
Copy-Item src-tauri/resources (Join-Path $tas 'resources') -Recurse
# Un .gitkeep n'a rien à faire dans le paquet.
Get-ChildItem $tas -Recurse -Force -Filter '.git*' | Remove-Item -Force
foreach ($image in 'StoreLogo.png', 'Square150x150Logo.png', 'Square44x44Logo.png') {
  Copy-Item (Join-Path 'src-tauri/icons' $image) (Join-Path $tas 'Assets')
}

# Le x64 émulé qu'embarque le paquet ARM64 demande Windows 11.
$min = if ($Arch -eq 'arm64') { '10.0.22000.0' } else { '10.0.19041.0' }
$xml = [System.Security.SecurityElement]
$manifeste = (Get-Content scripts/msix/AppxManifest.xml -Raw).
  Replace('@NAME@', $xml::Escape($Name)).
  Replace('@PUBLISHER@', $xml::Escape($Publisher)).
  Replace('@PUBLISHER_DISPLAY_NAME@', $xml::Escape($PublisherDisplayName)).
  Replace('@VERSION@', $version).
  Replace('@ARCH@', $Arch).
  Replace('@MIN_VERSION@', $min)
Set-Content (Join-Path $tas 'AppxManifest.xml') $manifeste -Encoding utf8

# makeappx vient avec le SDK Windows ; le plus récent, de l'architecture de la machine si elle y est.
$kits = "${env:ProgramFiles(x86)}\Windows Kits\10\bin"
$makeappx = @(
  Get-ChildItem "$kits\10.0.*\x64\makeappx.exe" -ErrorAction SilentlyContinue
  Get-ChildItem "$kits\10.0.*\arm64\makeappx.exe" -ErrorAction SilentlyContinue
) | Where-Object { $_ } |
  Sort-Object { $_.FullName -match "\\$($env:PROCESSOR_ARCHITECTURE -replace 'AMD64', 'x64')\\" }, FullName |
  Select-Object -Last 1
if (-not $makeappx) { throw "makeappx.exe introuvable sous $kits (SDK Windows)" }

$paquet = Join-Path $Sortie "klythi_${version}_$Arch.msix"
& $makeappx.FullName pack /o /d $tas /p $paquet
if ($LASTEXITCODE -ne 0) { throw "makeappx pack a échoué" }
Remove-Item $tas -Recurse -Force
Write-Host "Paquet : $paquet"
