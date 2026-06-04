#!/usr/bin/env bash
# DSL-Lang installer for macOS and Linux
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/dsl-lang/dsl-lang/main/install/install.sh | sh
#
# Options (set as environment variables before piping):
#   DSL_LANG_VERSION=1.2.0   Install a specific version (default: latest)
#   DSL_LANG_FULL=1          Install the full build (includes --compile via LLVM)
#   DSL_LANG_INSTALL_DIR=... Installation directory (default: $HOME/.dsl-lang)
#   DSL_LANG_NO_PATH=1       Skip modifying shell config files

set -euo pipefail

REPO="https://github.com/dsl-lang/dsl-lang"
VERSION="${DSL_LANG_VERSION:-latest}"
INSTALL_DIR="${DSL_LANG_INSTALL_DIR:-$HOME/.dsl-lang}"
BIN_DIR="$INSTALL_DIR/bin"
FULL="${DSL_LANG_FULL:-0}"
NO_PATH="${DSL_LANG_NO_PATH:-0}"

# ── Colours ───────────────────────────────────────────────────────────────────
RED='\033[0;31m'; GREEN='\033[0;32m'; YELLOW='\033[1;33m'
BOLD='\033[1m'; RESET='\033[0m'
info()    { printf "${BOLD}info${RESET}: %s\n" "$*"; }
success() { printf "${GREEN}${BOLD}ok${RESET}: %s\n" "$*"; }
warn()    { printf "${YELLOW}${BOLD}warning${RESET}: %s\n" "$*"; }
err()     { printf "${RED}${BOLD}error${RESET}: %s\n" "$*" >&2; exit 1; }

# ── Platform detection ────────────────────────────────────────────────────────
OS=$(uname -s)
ARCH=$(uname -m)

case "$OS-$ARCH" in
  Linux-x86_64)   TARGET="x86_64-unknown-linux-gnu" ;;
  Linux-aarch64)  TARGET="aarch64-unknown-linux-gnu" ;;
  Darwin-x86_64)  TARGET="x86_64-apple-darwin" ;;
  Darwin-arm64)   TARGET="aarch64-apple-darwin" ;;
  *)
    err "Unsupported platform: $OS-$ARCH
Please build from source: $REPO" ;;
esac

info "Detected platform: $OS / $ARCH → $TARGET"

# ── Check dependencies ────────────────────────────────────────────────────────
for cmd in curl tar; do
  command -v "$cmd" >/dev/null 2>&1 || err "'$cmd' is required but not found. Please install it."
done

# ── Resolve version ───────────────────────────────────────────────────────────
if [ "$VERSION" = "latest" ]; then
  info "Fetching latest version..."
  VERSION=$(curl -sf "https://api.github.com/repos/dsl-lang/dsl-lang/releases/latest" \
    | grep '"tag_name"' \
    | sed 's/.*"v\([^"]*\)".*/\1/') \
    || err "Could not fetch latest version from GitHub. Set DSL_LANG_VERSION=x.y.z to install a specific version."
  info "Latest version: v${VERSION}"
fi

# ── Choose variant ────────────────────────────────────────────────────────────
if [ "$FULL" = "1" ]; then
  ARCHIVE="dsl-lang-full-v${VERSION}-${TARGET}.tar.gz"
  info "Installing full build (REPL + interpreter + --compile)"
else
  ARCHIVE="dsl-lang-v${VERSION}-${TARGET}.tar.gz"
  info "Installing base build (REPL + interpreter; no --compile)"
  info "For native compilation, re-run with: DSL_LANG_FULL=1 $0"
fi

DOWNLOAD_URL="${REPO}/releases/download/v${VERSION}/${ARCHIVE}"
CHECKSUM_URL="${REPO}/releases/download/v${VERSION}/checksums.txt"

# ── Download ──────────────────────────────────────────────────────────────────
TMP_DIR=$(mktemp -d)
trap 'rm -rf "$TMP_DIR"' EXIT

info "Downloading $ARCHIVE..."
curl -fsSL --progress-bar "$DOWNLOAD_URL" -o "$TMP_DIR/$ARCHIVE" \
  || err "Download failed. Check your internet connection or visit $REPO/releases"

# Verify checksum if sha256sum / shasum is available
if command -v sha256sum >/dev/null 2>&1; then
  info "Verifying checksum..."
  curl -fsSL "$CHECKSUM_URL" -o "$TMP_DIR/checksums.txt" 2>/dev/null || true
  if [ -f "$TMP_DIR/checksums.txt" ]; then
    cd "$TMP_DIR"
    sha256sum --check --ignore-missing checksums.txt >/dev/null 2>&1 \
      && success "Checksum verified" \
      || warn "Checksum mismatch — proceeding anyway (verify manually)"
    cd - >/dev/null
  fi
elif command -v shasum >/dev/null 2>&1; then
  info "Verifying checksum..."
  curl -fsSL "$CHECKSUM_URL" -o "$TMP_DIR/checksums.txt" 2>/dev/null || true
  if [ -f "$TMP_DIR/checksums.txt" ]; then
    EXPECTED=$(grep "$ARCHIVE" "$TMP_DIR/checksums.txt" | awk '{print $1}')
    ACTUAL=$(shasum -a 256 "$TMP_DIR/$ARCHIVE" | awk '{print $1}')
    [ "$EXPECTED" = "$ACTUAL" ] \
      && success "Checksum verified" \
      || warn "Checksum mismatch — proceeding anyway (verify manually)"
  fi
fi

# ── Extract ───────────────────────────────────────────────────────────────────
info "Installing to $BIN_DIR..."
mkdir -p "$BIN_DIR"
tar -xzf "$TMP_DIR/$ARCHIVE" -C "$TMP_DIR"

# Find the extracted bin/ directory (strip the top-level folder)
EXTRACTED_DIR=$(find "$TMP_DIR" -mindepth 1 -maxdepth 1 -type d | head -1)
cp "$EXTRACTED_DIR/bin/"* "$BIN_DIR/" 2>/dev/null || true
chmod +x "$BIN_DIR"/dsl-lang "$BIN_DIR"/dsl-pkg 2>/dev/null || true

# Create 'dsl' as a short alias for 'dsl-lang'
if [ -f "$BIN_DIR/dsl-lang" ] && [ ! -e "$BIN_DIR/dsl" ]; then
  ln -s "$BIN_DIR/dsl-lang" "$BIN_DIR/dsl"
fi

success "Binaries installed to $BIN_DIR"

# ── PATH setup ────────────────────────────────────────────────────────────────
PATH_LINE='export PATH="$HOME/.dsl-lang/bin:$PATH"'

add_to_path() {
  local rc="$1"
  if [ -f "$rc" ] && ! grep -q 'dsl-lang' "$rc"; then
    printf '\n# DSL-Lang\n%s\n' "$PATH_LINE" >> "$rc"
    info "Added PATH entry to $rc"
  fi
}

if [ "$NO_PATH" != "1" ]; then
  SHELL_NAME=$(basename "${SHELL:-sh}")
  case "$SHELL_NAME" in
    zsh)
      add_to_path "$HOME/.zshrc"
      ;;
    bash)
      add_to_path "$HOME/.bashrc"
      add_to_path "$HOME/.bash_profile"
      ;;
    fish)
      FISH_CONFIG="$HOME/.config/fish/config.fish"
      mkdir -p "$(dirname "$FISH_CONFIG")"
      if ! grep -q 'dsl-lang' "$FISH_CONFIG" 2>/dev/null; then
        printf '\n# DSL-Lang\nset -x PATH "$HOME/.dsl-lang/bin" $PATH\n' >> "$FISH_CONFIG"
        info "Added PATH entry to $FISH_CONFIG"
      fi
      ;;
    *)
      warn "Unknown shell '$SHELL_NAME'. Add this line to your shell config manually:"
      echo "  $PATH_LINE"
      ;;
  esac
fi

# ── Done ──────────────────────────────────────────────────────────────────────
echo ""
success "DSL-Lang v${VERSION} installed!"
echo ""
echo "  ${BOLD}Restart your terminal${RESET}, then run:"
echo ""
echo "    dsl --version"
echo "    dsl              # start the REPL"
echo "    dsl script.dsl   # run a script"
echo "    dsl-lang         # also works (full name)"
echo ""
if [ "$FULL" != "1" ]; then
  echo "  To also enable native compilation (--compile):"
  echo "    DSL_LANG_FULL=1 curl -fsSL $REPO/main/install/install.sh | sh"
  echo ""
fi
echo "  Documentation: $REPO"
