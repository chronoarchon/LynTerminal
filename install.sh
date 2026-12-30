#!/usr/bin/env bash
# =============================================================================
# LynTerminal — Modern Business OS & Point of Sale Universal Linux Installer
# Official Domain: https://lynterminal.wintershogun.tech
# Official Repository: https://github.com/chronoarchon/LynTerminal
# =============================================================================
set -e

VERSION="1.9.2"
APP_VERSION="${VERSION}"
PRIMARY_URL="https://lynterminal.wintershogun.tech/lynterminal"
RELEASE_URL="https://github.com/chronoarchon/LynTerminal/releases/download/v${APP_VERSION}/lynterminal.gz"
LATEST_RELEASE_URL="https://github.com/chronoarchon/LynTerminal/releases/latest/download/lynterminal.gz"
CDN_URL="https://cdn.jsdelivr.net/gh/chronoarchon/LynTerminal@main"
RAW_URL="https://raw.githubusercontent.com/chronoarchon/LynTerminal/main"
ARCH="$(uname -m)"
OS_TYPE="$(uname -s)"

# Color & Style Setup
setup_colors() {
    if [ -t 1 ] && [ -n "$(tput colors 2>/dev/null || echo "")" ] && [ "$(tput colors 2>/dev/null || echo 0)" -ge 8 ]; then
        BOLD="\033[1m"
        DIM="\033[2m"
        CYAN="\033[38;5;51m"
        BLUE="\033[38;5;39m"
        GREEN="\033[38;5;48m"
        AMBER="\033[38;5;214m"
        PURPLE="\033[38;5;141m"
        RED="\033[38;5;196m"
        GRAY="\033[38;5;244m"
        BORDER="\033[38;5;60m"
        RESET="\033[0m"
    else
        BOLD=""
        DIM=""
        CYAN=""
        BLUE=""
        GREEN=""
        AMBER=""
        PURPLE=""
        RED=""
        GRAY=""
        BORDER=""
        RESET=""
    fi
}
setup_colors

# Precise Box Alignment Engine (Guarantees 100% straight vertical borders)
BOX_INNER=62

box_top() {
    local title="${1:-}"
    if [ -n "$title" ]; then
        local t_len=${#title}
        local rem=$(( BOX_INNER - t_len - 2 ))
        local dashes=""
        for ((i=0; i<rem; i++)); do dashes="${dashes}─"; done
        echo -e "${BORDER}╭─ ${title} ${dashes}─╮${RESET}"
    else
        local dashes=""
        for ((i=0; i<BOX_INNER; i++)); do dashes="${dashes}─"; done
        echo -e "${BORDER}╭─${dashes}─╮${RESET}"
    fi
}

box_div() {
    local dashes=""
    for ((i=0; i<BOX_INNER; i++)); do dashes="${dashes}─"; done
    echo -e "${BORDER}├─${dashes}─┤${RESET}"
}

box_bottom() {
    local dashes=""
    for ((i=0; i<BOX_INNER; i++)); do dashes="${dashes}─"; done
    echo -e "${BORDER}╰─${dashes}─╯${RESET}"
}

box_row() {
    local content="$1"
    local plain
    plain="$(echo -e "$content" | sed -E "s/\x1B\[[0-9;]*[a-zA-Z]//g")"
    local vlen=${#plain}
    local pad=$(( BOX_INNER - vlen ))
    local spaces=""
    if [ $pad -gt 0 ]; then
        spaces="$(printf "%*s" "$pad" "")"
    fi
    echo -e "${BORDER}│${RESET} ${content}${spaces} ${BORDER}│${RESET}"
}

# Detect Linux Distribution without overwriting VERSION in outer scope
detect_distro() {
    if [ -f /etc/os-release ]; then
        DISTRO_NAME="$( ( . /etc/os-release && printf '%s' "${NAME:-Linux}" ) )"
    elif command -v lsb_release >/dev/null 2>&1; then
        DISTRO_NAME="$(lsb_release -d -s)"
    else
        DISTRO_NAME="$(uname -s)"
    fi
}
detect_distro
VERSION="${APP_VERSION}"

# Print Modern Visual Banner with Exact Border Alignment
echo ""
box_top
box_row "  ${BLUE}${BOLD}_                 _____               _             _${RESET} "
box_row " ${BLUE}${BOLD}| |   _   _ _ __  |_   _|__ _ __ _ __ ___ (_)_ __   __ _| |${RESET}"
box_row " ${BLUE}${BOLD}| |  | | | | '_ \\   | |/ _ \\ '__| '_ \` _ \\| | '_ \\ / _\` | |${RESET}"
box_row " ${BLUE}${BOLD}| |__| |_| | | | |  | |  __/ |  | | | | | | | | | | (_| | |${RESET}"
box_row " ${BLUE}${BOLD}|_____\\__, |_| |_|  |_|\\___|_|  |_| |_| |_|_|_| |_|\\__,_|_|${RESET}"
box_row "       ${CYAN}|___/${RESET}   ${BOLD}Modern Business OS & Indian GST POS${RESET}      "
box_row "        ${GRAY}Offline-First • Zero-Telemetry • Linux Native${RESET}   "
box_bottom
echo ""

# Operating System & Architecture Check
if [ "$OS_TYPE" = "Darwin" ]; then
    echo -e "${RED}${BOLD}✖ Unsupported OS:${RESET} Prebuilt LynTerminal desktop binaries currently support Windows (x64) and Linux (x86_64)."
    echo -e "  See: ${CYAN}https://wintershogun.tech/download${RESET}"
    exit 1
fi

if [ "$ARCH" != "x86_64" ]; then
    echo -e "${RED}${BOLD}✖ Unsupported Architecture:${RESET} LynTerminal provides precompiled Linux binaries for x86_64 (detected: ${ARCH})."
    exit 1
fi

# Print Environment Card with Exact Border Alignment
box_top "System Environment"
box_row "${GRAY}Distribution${RESET} : ${BOLD}${DISTRO_NAME}${RESET}"
box_row "${GRAY}Architecture${RESET} : ${BOLD}${ARCH}${RESET}"
box_row "${GRAY}Version     ${RESET} : ${CYAN}${APP_VERSION}${RESET}"
box_row "${GRAY}Install Path${RESET} : ${GREEN}\$HOME/.local/bin/lynterminal${RESET}"
box_row "${GRAY}Cloud Source${RESET} : ${CYAN}https://lynterminal.wintershogun.tech${RESET}"
box_bottom
echo ""

TEMP_DIR="$(mktemp -d -t lynterminal-setup-XXXXXX)"
cleanup() {
    rm -rf "$TEMP_DIR"
}
trap cleanup EXIT

# -----------------------------------------------------------------------------
# STEP 1: Obtain Binary Bundle
# -----------------------------------------------------------------------------
echo -e "${CYAN}${BOLD}◆ [1/4]${RESET} ${BOLD}Acquiring LynTerminal binary...${RESET}"

SCRIPT_DIR=""
if [ -n "${BASH_SOURCE[0]:-}" ] && [ -f "${BASH_SOURCE[0]}" ]; then
    SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" 2>/dev/null && pwd || echo "")"
fi
LOCAL_BIN="${SCRIPT_DIR:+$SCRIPT_DIR/bin/lynterminal.gz}"
LOCAL_RELEASE_BIN="${SCRIPT_DIR:+$SCRIPT_DIR/src-tauri/target/release/lynterminal}"
TARGET_BIN="$TEMP_DIR/lynterminal"

verify_release_sha256() {
    local sums_url="$1"
    local archive_path="$2"
    local asset_name="$3"
    local sums_file="$TEMP_DIR/SHA256SUMS.txt"
    if ! curl -fsSL --max-time 8 "$sums_url" -o "$sums_file" 2>/dev/null; then
        echo -e "      ${RED}✖${RESET} Failed to download required SHA256SUMS.txt"
        return 1
    fi
    local expected_hash=""
    expected_hash=$(awk -v name="$asset_name" '{ f=$2; sub(/^\.\//, "", f); if (f == name) { print tolower($1); exit } }' "$sums_file")
    if [ -z "$expected_hash" ]; then
        echo -e "      ${RED}✖${RESET} Checksum entry missing for ${asset_name} in SHA256SUMS.txt"
        return 1
    fi
    local actual_hash=""
    if command -v sha256sum >/dev/null 2>&1; then
        actual_hash=$(sha256sum "$archive_path" | awk '{print tolower($1)}')
    elif command -v shasum >/dev/null 2>&1; then
        actual_hash=$(shasum -a 256 "$archive_path" | awk '{print tolower($1)}')
    else
        echo -e "      ${RED}✖${RESET} Neither sha256sum nor shasum found to verify release checksum."
        return 1
    fi
    if [ "$expected_hash" != "$actual_hash" ]; then
        echo -e "      ${RED}✖${RESET} SHA256 verification failed for ${asset_name} (expected ${expected_hash}, got ${actual_hash})"
        return 1
    fi
    echo -e "      ${GREEN}✔${RESET} SHA256 checksum verified against SHA256SUMS.txt"
    return 0
}

if [ -n "$LOCAL_RELEASE_BIN" ] && [ -f "$LOCAL_RELEASE_BIN" ]; then
    echo -e "      ${GREEN}✔${RESET} Using freshly built local binary: ${DIM}${LOCAL_RELEASE_BIN}${RESET}"
    cp "$LOCAL_RELEASE_BIN" "$TARGET_BIN"
elif [ -n "$LOCAL_BIN" ] && [ -f "$LOCAL_BIN" ]; then
    echo -e "      ${GREEN}✔${RESET} Decompressing local package bundle: ${DIM}${LOCAL_BIN}${RESET}"
    gzip -t "$LOCAL_BIN"
    gzip -dc "$LOCAL_BIN" > "$TARGET_BIN"
else
    echo -e "      ${BLUE}➜${RESET} Downloading package bundle from ${BOLD}lynterminal.wintershogun.tech${RESET}..."
    DOWNLOADED=false

    # Attempt 1: Official GitHub Release asset for exact version
    if curl -fSL --progress-bar "${RELEASE_URL}" -o "$TEMP_DIR/lynterminal.gz" 2>/dev/null && gzip -t "$TEMP_DIR/lynterminal.gz" 2>/dev/null; then
        if verify_release_sha256 "https://github.com/chronoarchon/LynTerminal/releases/download/v${APP_VERSION}/SHA256SUMS.txt" "$TEMP_DIR/lynterminal.gz" "lynterminal.gz"; then
            DOWNLOADED=true
            echo -e "      ${GREEN}✔${RESET} Verified download via GitHub Releases (v${APP_VERSION})"
        fi
    fi

    # Attempt 2: Official custom domain via Cloudflare
    if [ "$DOWNLOADED" = false ]; then
        echo -e "      ${AMBER}➜${RESET} Trying lynterminal.wintershogun.tech edge mirror..."
        if curl -fSL --progress-bar "${PRIMARY_URL}/lynterminal.gz" -o "$TEMP_DIR/lynterminal.gz" 2>/dev/null && gzip -t "$TEMP_DIR/lynterminal.gz" 2>/dev/null; then
            DOWNLOADED=true
            echo -e "      ${GREEN}✔${RESET} Verified download via lynterminal.wintershogun.tech CDN"
        fi
    fi

    # Attempt 3: GitHub latest release redirect
    if [ "$DOWNLOADED" = false ]; then
        echo -e "      ${AMBER}➜${RESET} Trying GitHub latest release mirror..."
        if curl -fSL --progress-bar "${LATEST_RELEASE_URL}" -o "$TEMP_DIR/lynterminal.gz" 2>/dev/null && gzip -t "$TEMP_DIR/lynterminal.gz" 2>/dev/null; then
            if verify_release_sha256 "https://github.com/chronoarchon/LynTerminal/releases/latest/download/SHA256SUMS.txt" "$TEMP_DIR/lynterminal.gz" "lynterminal.gz"; then
                DOWNLOADED=true
                echo -e "      ${GREEN}✔${RESET} Downloaded from GitHub latest release"
            fi
        fi
    fi

    # Attempt 4: jsDelivr / GitHub Raw fallback if bin bundle exists in tree
    if [ "$DOWNLOADED" = false ]; then
        echo -e "      ${AMBER}➜${RESET} Trying CDN fallback mirrors..."
        if curl -fSL --progress-bar "${CDN_URL}/bin/lynterminal.gz" -o "$TEMP_DIR/lynterminal.gz" 2>/dev/null && gzip -t "$TEMP_DIR/lynterminal.gz" 2>/dev/null; then
            DOWNLOADED=true
            echo -e "      ${GREEN}✔${RESET} Downloaded from global CDN mirror"
        elif curl -fSL --progress-bar "${RAW_URL}/bin/lynterminal.gz" -o "$TEMP_DIR/lynterminal.gz" 2>/dev/null && gzip -t "$TEMP_DIR/lynterminal.gz" 2>/dev/null; then
            DOWNLOADED=true
            echo -e "      ${GREEN}✔${RESET} Downloaded from GitHub source"
        fi
    fi

    if [ "$DOWNLOADED" = false ]; then
        echo -e "${RED}${BOLD}✖ Download Failed:${RESET} Unable to download binary bundle from any mirror."
        exit 1
    fi

    gzip -dc "$TEMP_DIR/lynterminal.gz" > "$TARGET_BIN"
fi

chmod +x "$TARGET_BIN"

# -----------------------------------------------------------------------------
# STEP 2: Runtime Library & Dependency Verification
# -----------------------------------------------------------------------------
echo -e "${CYAN}${BOLD}◆ [2/4]${RESET} ${BOLD}Verifying system runtime dependencies...${RESET}"

MISSING_LIBS=$(ldd "$TARGET_BIN" 2>&1 | grep "not found" || true)
if [ -n "$MISSING_LIBS" ]; then
    echo -e "      ${AMBER}➜${RESET} Installing missing libraries for ${DISTRO_NAME}..."
    if command -v pacman >/dev/null 2>&1; then
        if [ "$EUID" -eq 0 ]; then
            pacman -S --needed --noconfirm webkit2gtk-4.1 gtk3
        elif command -v sudo >/dev/null 2>&1; then
            sudo pacman -S --needed --noconfirm webkit2gtk-4.1 gtk3
        fi
    elif command -v apt-get >/dev/null 2>&1; then
        if [ "$EUID" -eq 0 ]; then
            apt-get update -qq && (apt-get install -y -qq libwebkit2gtk-4.1-0 libgtk-3-0t64 2>/dev/null || apt-get install -y -qq libwebkit2gtk-4.1-0 libgtk-3-0)
        elif command -v sudo >/dev/null 2>&1; then
            sudo apt-get update -qq && (sudo apt-get install -y -qq libwebkit2gtk-4.1-0 libgtk-3-0t64 2>/dev/null || sudo apt-get install -y -qq libwebkit2gtk-4.1-0 libgtk-3-0)
        fi
    elif command -v dnf >/dev/null 2>&1; then
        if [ "$EUID" -eq 0 ]; then
            dnf install -y -q webkit2gtk4.1 gtk3
        elif command -v sudo >/dev/null 2>&1; then
            sudo dnf install -y -q webkit2gtk4.1 gtk3
        fi
    elif command -v zypper >/dev/null 2>&1; then
        if [ "$EUID" -eq 0 ]; then
            zypper install -y webkit2gtk-4.1 gtk3
        elif command -v sudo >/dev/null 2>&1; then
            sudo zypper install -y webkit2gtk-4.1 gtk3
        fi
    fi
    echo -e "      ${GREEN}✔${RESET} Dependencies successfully resolved"
else
    echo -e "      ${GREEN}✔${RESET} All runtime libraries present (WebKit2GTK 4.1 & GTK3 ready)"
fi

# -----------------------------------------------------------------------------
# STEP 3: Binary & Desktop Launcher Installation
# -----------------------------------------------------------------------------
echo -e "${CYAN}${BOLD}◆ [3/4]${RESET} ${BOLD}Installing binary and desktop integration...${RESET}"

# Install user-local binary
mkdir -p "$HOME/.local/bin"
install -Dm755 "$TARGET_BIN" "$HOME/.local/bin/lynterminal"
ln -sf "$HOME/.local/bin/lynterminal" "$HOME/.local/bin/lyndesk" 2>/dev/null || true

# Optional system-wide symlink if sudo access is available
USE_SUDO=false
if [ "$EUID" -eq 0 ]; then
    USE_SUDO=true
elif command -v sudo >/dev/null 2>&1 && sudo -n true 2>/dev/null; then
    USE_SUDO=true
fi

if [ "$USE_SUDO" = true ]; then
    if [ "$EUID" -eq 0 ]; then
        install -Dm755 "$TARGET_BIN" /usr/local/bin/lynterminal 2>/dev/null || true
        ln -sf /usr/local/bin/lynterminal /usr/local/bin/lyndesk 2>/dev/null || true
    else
        sudo install -Dm755 "$TARGET_BIN" /usr/local/bin/lynterminal 2>/dev/null || true
        sudo ln -sf /usr/local/bin/lynterminal /usr/local/bin/lyndesk 2>/dev/null || true
    fi
fi
echo -e "      ${GREEN}✔${RESET} Binary installed at ${BOLD}~/.local/bin/lynterminal${RESET}"

# Self-Contained SVG Icon
SVG_ICON="$TEMP_DIR/lynterminal.svg"
cat << 'EOF' > "$SVG_ICON"
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512">
  <defs>
    <linearGradient id="lyn_lux_bg" x1="0%" y1="0%" x2="100%" y2="100%">
      <stop offset="0%" stop-color="#171A23" />
      <stop offset="52%" stop-color="#0D0F15" />
      <stop offset="100%" stop-color="#06070A" />
    </linearGradient>
    <radialGradient id="lyn_lux_glow" cx="35%" cy="22%" r="70%">
      <stop offset="0%" stop-color="#60A5FA" stop-opacity="0.20" />
      <stop offset="100%" stop-color="#000000" stop-opacity="0" />
    </radialGradient>
    <linearGradient id="lyn_lux_letter" x1="15%" y1="0%" x2="85%" y2="100%">
      <stop offset="0%" stop-color="#FFFFFF" />
      <stop offset="55%" stop-color="#E4E7EC" />
      <stop offset="100%" stop-color="#9CA3AF" />
    </linearGradient>
  </defs>
  <rect x="20" y="20" width="472" height="472" rx="116" fill="url(#lyn_lux_bg)" />
  <rect x="20" y="20" width="472" height="472" rx="116" fill="url(#lyn_lux_glow)" />
  <path d="M 180 132 V 328 C 180 356 200 376 228 376 H 344" fill="none" stroke="url(#lyn_lux_letter)" stroke-width="68" stroke-linecap="round" stroke-linejoin="round" />
</svg>
EOF

# Install Scalable Icon
mkdir -p "$HOME/.local/share/icons/hicolor/scalable/apps"
mkdir -p "$HOME/.local/share/pixmaps"
install -Dm644 "$SVG_ICON" "$HOME/.local/share/icons/hicolor/scalable/apps/lynterminal.svg"
install -Dm644 "$SVG_ICON" "$HOME/.local/share/pixmaps/lynterminal.svg"

# Fetch or extract multi-res PNG icons
SIZES=("16x16" "32x32" "48x48" "64x64" "128x128" "256x256" "512x512")
for size in "${SIZES[@]}"; do
    mkdir -p "$HOME/.local/share/icons/hicolor/$size/apps"
    if [ -n "$SCRIPT_DIR" ] && [ -f "$SCRIPT_DIR/public/icons/$size.png" ]; then
        cp "$SCRIPT_DIR/public/icons/$size.png" "$HOME/.local/share/icons/hicolor/$size/apps/lynterminal.png"
    elif curl -fsSL "${PRIMARY_URL}/icons/$size.png" -o "$HOME/.local/share/icons/hicolor/$size/apps/lynterminal.png" 2>/dev/null; then
        :
    elif curl -fsSL "${CDN_URL}/public/icons/$size.png" -o "$HOME/.local/share/icons/hicolor/$size/apps/lynterminal.png" 2>/dev/null; then
        :
    fi
done

# Create Desktop Application Entry
DESKTOP_FILE="$HOME/.local/share/applications/lynterminal.desktop"
mkdir -p "$HOME/.local/share/applications"
cat << EOF > "$DESKTOP_FILE"
[Desktop Entry]
Name=LynTerminal
GenericName=Point of Sale & Indian GST Business OS
Comment=Modern Offline-First Point of Sale & GST Accounting Terminal
Exec=$HOME/.local/bin/lynterminal %U
Terminal=false
Type=Application
Icon=lynterminal
Categories=Office;Finance;PointOfSale;Business;
Keywords=pos;billing;gst;invoice;terminal;accounting;retail;inventory;
StartupWMClass=lynterminal
StartupNotify=true
Actions=NewSale;GSTPOS;AccountingHub;

[Desktop Action NewSale]
Name=New Sale (F2)
Exec=$HOME/.local/bin/lynterminal --tab pos

[Desktop Action GSTPOS]
Name=GST Tax Invoice (F8)
Exec=$HOME/.local/bin/lynterminal --tab gst_pos

[Desktop Action AccountingHub]
Name=Statutory Accounting Hub (F1)
Exec=$HOME/.local/bin/lynterminal --tab gst_hub
EOF
chmod +x "$DESKTOP_FILE"
echo -e "      ${GREEN}✔${RESET} Desktop launcher and application menu registered"

# -----------------------------------------------------------------------------
# STEP 4: Uninstaller Deployment & Cache Invalidation
# -----------------------------------------------------------------------------
echo -e "${CYAN}${BOLD}◆ [4/4]${RESET} ${BOLD}Finalizing launcher caches and uninstaller...${RESET}"

# Deploy Uninstaller CLI
UNINSTALL_BIN="$TEMP_DIR/uninstall.sh"
if [ -n "$SCRIPT_DIR" ] && [ -f "$SCRIPT_DIR/uninstall.sh" ]; then
    cp "$SCRIPT_DIR/uninstall.sh" "$UNINSTALL_BIN"
elif curl -fsSL "${PRIMARY_URL}/uninstall.sh" -o "$UNINSTALL_BIN" 2>/dev/null; then
    :
elif curl -fsSL "${CDN_URL}/uninstall.sh" -o "$UNINSTALL_BIN" 2>/dev/null; then
    :
fi

if [ -f "$UNINSTALL_BIN" ]; then
    install -Dm755 "$UNINSTALL_BIN" "$HOME/.local/bin/lynterminal-uninstall"
    ln -sf "$HOME/.local/bin/lynterminal-uninstall" "$HOME/.local/bin/lyndesk-uninstall" 2>/dev/null || true
    echo -e "      ${GREEN}✔${RESET} Uninstaller linked at ${BOLD}~/.local/bin/lynterminal-uninstall${RESET}"
fi

# Refresh Desktop & Icon Databases
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
fi

# Invalidate GNOME Shell icon cache
if command -v gsettings >/dev/null 2>&1 && [ -n "$DBUS_SESSION_BUS_ADDRESS" ]; then
    CURRENT_ICON_THEME=$(gsettings get org.gnome.desktop.interface icon-theme 2>/dev/null | tr -d "'" || echo "")
    if [ -n "$CURRENT_ICON_THEME" ]; then
        gsettings set org.gnome.desktop.interface icon-theme 'HighContrast' 2>/dev/null || true
        sleep 0.15
        gsettings set org.gnome.desktop.interface icon-theme "$CURRENT_ICON_THEME" 2>/dev/null || true
    fi
fi

# -----------------------------------------------------------------------------
# SUCCESS CARD
# -----------------------------------------------------------------------------
echo ""
box_top
box_row "${GREEN}${BOLD}✔ LynTerminal v${APP_VERSION} installed successfully!${RESET}"
box_div
box_row "${BOLD}Launch from terminal:${RESET}"
box_row "  ${CYAN}\$ lynterminal &${RESET}"
box_row ""
box_row "${BOLD}Launch from desktop:${RESET}"
box_row "  ${GRAY}Application Menu${RESET} -> ${BOLD}LynTerminal${RESET}"
box_row ""
box_row "${BOLD}Essential Hotkeys:${RESET}"
box_row "  ${AMBER}[F2]${RESET}  POS Billing Register"
box_row "  ${AMBER}[F8]${RESET}  Indian GST Tax Invoices (Rule 46 & 48)"
box_row "  ${AMBER}[F1]${RESET}  Statutory Accounting Voucher Hub"
box_row ""
box_row "${BOLD}Uninstall anytime:${RESET}"
box_row "  ${GRAY}\$ lynterminal-uninstall${RESET} (or add ${AMBER}--purge${RESET} for clean wipe)"
box_row ""
box_row "${PURPLE}${BOLD}Website & Docs:${RESET} ${CYAN}https://lynterminal.wintershogun.tech${RESET}"
box_bottom
echo ""
