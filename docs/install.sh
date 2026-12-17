#!/usr/bin/env sh
set -eu

REPO="${CHITA_REPO:-armitageCash/chita}"
VERSION="${CHITA_VERSION:-latest}"
BIN_NAME="chita"

os="$(uname -s | tr '[:upper:]' '[:lower:]')"
arch="$(uname -m)"

case "$os" in
  linux) os="linux" ;;
  darwin) os="macos" ;;
  mingw*|msys*|cygwin*) os="windows" ;;
  *) echo "OS no soportado: $os" >&2; exit 1 ;;
 esac

case "$arch" in
  x86_64|amd64) arch="x86_64" ;;
  arm64|aarch64) arch="aarch64" ;;
  *) echo "Arquitectura no soportada: $arch" >&2; exit 1 ;;
 esac

if [ "$os" = "macos" ]; then target="${arch}-apple-darwin"; fi
if [ "$os" = "linux" ]; then target="${arch}-unknown-linux-gnu"; fi
if [ "$os" = "windows" ]; then target="${arch}-pc-windows"; BIN_NAME="chita.exe"; fi

if [ "$VERSION" = "latest" ]; then
  api="https://api.github.com/repos/${REPO}/releases/latest"
else
  api="https://api.github.com/repos/${REPO}/releases/tags/${VERSION}"
fi

echo "Resolviendo release ${VERSION} para ${target}..."
json="$(curl -fsSL "$api")"

asset_url="$(printf '%s' "$json" | grep -o "https://[^\"]*${target}[^\"]*" | grep -v '\.sha256$' | grep -v '\.sig$' | head -n 1 || true)"
if [ -z "$asset_url" ]; then
  echo "No se encontró asset para ${target} en la release ${VERSION}." >&2
  echo "Revisa: https://github.com/${REPO}/releases" >&2
  exit 1
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
file="$tmp/$(basename "$asset_url")"
echo "Descargando $asset_url"
curl -fsSL -o "$file" "$asset_url"

# checksum (si existe .sha256 junto al asset)
sha_url="${asset_url}.sha256"
if curl -fsSL -o "$file.sha256" "$sha_url" 2>/dev/null; then
  echo "Verificando SHA256..."
  # normaliza CRLF (común en Windows/Git Bash) para evitar fallo de sha256sum -c
  tr -d '\r' < "$file.sha256" > "$file.sha256.tmp" && mv "$file.sha256.tmp" "$file.sha256"
  if command -v sha256sum >/dev/null 2>&1; then
    (cd "$tmp" && sha256sum -c "$(basename "$file").sha256")
  elif command -v shasum >/dev/null 2>&1; then
    expected="$(awk '{print $1}' "$file.sha256")"
    actual="$(shasum -a 256 "$file" | awk '{print $1}')"
    [ "$expected" = "$actual" ] || { echo "Checksum inválido" >&2; exit 1; }
  else
    echo "No hay herramienta SHA256, omitiendo verificación." >&2
  fi
fi

mkdir -p "$HOME/.local/bin"
case "$file" in
  *.tar.gz|*.tgz) tar -xzf "$file" -C "$tmp" ;;
  *.zip)
    if command -v unzip >/dev/null 2>&1; then
      unzip -q "$file" -d "$tmp"
    elif command -v powershell.exe >/dev/null 2>&1; then
      powershell.exe -NoProfile -Command "Expand-Archive -LiteralPath '$file' -DestinationPath '$tmp' -Force" >/dev/null
    elif command -v python >/dev/null 2>&1; then
      python -c "import zipfile,sys; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])" "$file" "$tmp"
    else
      echo "No se encontró unzip/powershell/python para extraer $file" >&2
      exit 1
    fi
    ;;
 esac

bin="$(find "$tmp" -type f -name "$BIN_NAME" | head -n 1 || true)"
if [ -z "$bin" ]; then
  # maybe the file itself is the binary
  if [ -f "$file" ] && [ ! "${file##*.tar.gz}" = "$file" ]; then :; else bin="$file"; fi
fi
chmod +x "$bin"
cp "$bin" "$HOME/.local/bin/$BIN_NAME"

echo "Instalado en $HOME/.local/bin/$BIN_NAME"
export PATH="$HOME/.local/bin:$PATH"
"$HOME/.local/bin/$BIN_NAME" --version || true
echo "Listo. Asegura que $HOME/.local/bin esté en tu PATH."
