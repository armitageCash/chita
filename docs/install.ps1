$ErrorActionPreference = 'Stop'

$Repo = if ($env:CHITA_REPO) { $env:CHITA_REPO } else { 'armitageCash/chita' }
$Version = if ($env:CHITA_VERSION) { $env:CHITA_VERSION } else { 'latest' }
$BinName = 'chita.exe'

$arch = if ([Environment]::Is64BitOperatingSystem) { 'x86_64' } else { 'x86' }
$target = "$arch-pc-windows-gnu" # ajusta si publicas msvc

if ($Version -eq 'latest') {
  $api = "https://api.github.com/repos/$Repo/releases/latest"
} else {
  $api = "https://api.github.com/repos/$Repo/releases/tags/$Version"
}

Write-Host "Resolviendo release $Version para $target..."
$release = Invoke-RestMethod -Uri $api -Headers @{ 'User-Agent' = 'chita-installer' }
$asset = $release.assets | Where-Object { $_.browser_download_url -match $target -and $_.name -notmatch '\.sha256$' -and $_.name -notmatch '\.sig$' } | Select-Object -First 1
if (-not $asset) {
  throw "No se encontró asset para $target en la release $Version. Revisa https://github.com/$Repo/releases"
}

$tmp = Join-Path $env:TEMP ("chita-install-" + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $tmp | Out-Null
$file = Join-Path $tmp $asset.name
Write-Host "Descargando $($asset.browser_download_url)"
Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $file -UseBasicParsing

$shaUrl = $asset.browser_download_url + '.sha256'
try {
  $shaFile = "$file.sha256"
  Invoke-WebRequest -Uri $shaUrl -OutFile $shaFile -UseBasicParsing
  $expected = (Get-Content $shaFile | Select-Object -First 1).Split(' ')[0].Trim().ToLower()
  $actual = (Get-FileHash -Algorithm SHA256 $file).Hash.ToLower()
  if ($expected -ne $actual) { throw "Checksum inválido" }
  Write-Host "SHA256 OK"
} catch {
  Write-Host "Checksum no verificado (no disponible o error): $($_.Exception.Message)"
}

if ($file.EndsWith('.zip')) { Expand-Archive -Path $file -DestinationPath $tmp -Force }
$bin = Get-ChildItem -Path $tmp -Recurse -Filter $BinName | Select-Object -First 1
if (-not $bin) { $bin = Get-Item $file }

$destDir = Join-Path $env:USERPROFILE '.chita\bin'
New-Item -ItemType Directory -Force -Path $destDir | Out-Null
$dest = Join-Path $destDir $BinName
Copy-Item $bin.FullName $dest -Force

$path = [Environment]::GetEnvironmentVariable('Path', 'User')
if ($path -notlike "*$destDir*") {
  [Environment]::SetEnvironmentVariable('Path', "$path;$destDir", 'User')
  $env:Path = "$env:Path;$destDir"
}

Write-Host "Instalado en $dest"
& $dest --version
Write-Host "Listo. Reinicia la terminal si el comando 'chita' no aparece."
