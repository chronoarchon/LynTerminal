#!/usr/bin/env bash
# =============================================================================
# LynTerminal — Non-Destructive Update Utility
# Safe updater with automatic pre-update SQLite database backup
# =============================================================================
set -e

REPO="chronoarchon/LynTerminal"
REPO_RAW="https://raw.githubusercontent.com/${REPO}/main"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
DB_DIR="$DATA_HOME/com.lynterminal.app"
DB_FILE="$DB_DIR/lynterminal.db"
LEGACY_DB_DIR="$DATA_HOME/com.lyndesk.app"
LEGACY_DB_FILE="$LEGACY_DB_DIR/lyndesk.db"
BACKUP_DIR="$DB_DIR/backups"
VAULT_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/lynterminal/vault"
ARCH="$(uname -m)"

BOLD="\033[1m"
GREEN="\033[0;32m"
BLUE="\033[0;34m"
YELLOW="\033[1;33m"
RED="\033[0;31m"
RESET="\033[0m"

echo -e "${BOLD}${BLUE}"
echo "  _                 _____               _             _ "
echo " | |   _   _ _ __  |_   _|__ _ __ _ __ ___ (_)_ __   __ _| |"
echo " | |  | | | | '_ \   | |/ _ \ '__| '_ \` _ \| | '_ \ / _\` | |"
echo " | |__| |_| | | | |  | |  __/ |  | | | | | | | | | | (_| | |"
echo " |_____\__, |_| |_|  |_|\___|_|  |_| |_| |_|_|_| |_|\__,_|_|"
echo "       |___/  Updater & Upgrade Engine"
echo -e "${RESET}"

if [ "$ARCH" != "x86_64" ]; then
    echo -e "${RED}Error: LynTerminal binaries are built for x86_64 Linux systems (detected: ${ARCH}).${RESET}"
    exit 1
fi

# Ensure migration from legacy database directory if present
if [ ! -f "$DB_FILE" ] && [ -f "$LEGACY_DB_FILE" ]; then
    echo -e "${BLUE}==>${RESET} Migrating legacy database to LynTerminal..."
    mkdir -p "$DB_DIR"
    cp "$LEGACY_DB_FILE" "$DB_FILE"
    [ -f "${LEGACY_DB_FILE}-wal" ] && cp "${LEGACY_DB_FILE}-wal" "${DB_FILE}-wal" || true
    [ -f "${LEGACY_DB_FILE}-shm" ] && cp "${LEGACY_DB_FILE}-shm" "${DB_FILE}-shm" || true
fi

# 1. Automatic Pre-Update Safety Backup (Zero Data Loss Guarantee)
if [ -f "$DB_FILE" ]; then
    echo -e "${BLUE}==>${RESET} ${BOLD}Step 1: Preserving local database snapshot before update...${RESET}"
    mkdir -p "$BACKUP_DIR" "$VAULT_DIR"
    TIMESTAMP="$(date +%Y%m%d_%H%M%S)"
    BACKUP_PATH="$BACKUP_DIR/lynterminal_pre_update_${TIMESTAMP}.db"
    VAULT_PATH="$VAULT_DIR/lynterminal_pre_update_${TIMESTAMP}.db"

    if command -v sqlite3 >/dev/null 2>&1; then
        sqlite3 "$DB_FILE" "PRAGMA wal_checkpoint(TRUNCATE);" >/dev/null 2>&1 || true
        sqlite3 "$DB_FILE" ".backup '$BACKUP_PATH'"
        QC_RES=$(sqlite3 "$BACKUP_PATH" "PRAGMA quick_check;" 2>/dev/null || echo "failed")
        if [ "$QC_RES" != "ok" ]; then
            echo -e "${RED}Error: Pre-update backup failed SQLite quick_check (${QC_RES}). Aborting update.${RESET}"
            rm -f "$BACKUP_PATH"
            exit 1
        fi
        cp "$BACKUP_PATH" "$VAULT_PATH"
    else
        cp "$DB_FILE" "$BACKUP_PATH"
        [ -f "${DB_FILE}-wal" ] && cp "${DB_FILE}-wal" "${BACKUP_PATH}-wal" || true
        [ -f "${DB_FILE}-shm" ] && cp "${DB_FILE}-shm" "${BACKUP_PATH}-shm" || true
        cp "$BACKUP_PATH" "$VAULT_PATH"
    fi
    echo -e "${GREEN}==>${RESET} Safety backup created at: ${BACKUP_PATH}"
else
    echo -e "${YELLOW}==>${RESET} No existing user database found; fresh installation."
fi

# 2. Query GitHub Releases for Latest Version
echo -e "${BLUE}==>${RESET} ${BOLD}Step 2: Checking latest release from GitHub (${REPO})...${RESET}"
LATEST_TAG=$( (curl -fsSL --max-time 10 -H "User-Agent: LynTerminal-Updater" "https://api.github.com/repos/${REPO}/releases/latest" || true) | grep '"tag_name":' | sed -E 's/.*"([^"]+)".*/\1/' | head -n1 || true)

if [ -z "$LATEST_TAG" ]; then
    echo -e "${RED}Error: Could not resolve latest release tag from GitHub API. Aborting to prevent downgrade.${RESET}"
    exit 1
fi
echo -e "${GREEN}==>${RESET} Target release: ${BOLD}${LATEST_TAG}${RESET}"

# 3. Download & Stage Updated Binary
TEMP_DIR="$(mktemp -d -t lynterminal-update-XXXXXX)"
cleanup() {
    rm -rf "$TEMP_DIR"
}
trap cleanup EXIT

TARGET_BIN="$TEMP_DIR/lynterminal"
SCRIPT_DIR=""
if [ -n "${BASH_SOURCE[0]:-}" ] && [ -f "${BASH_SOURCE[0]}" ]; then
    SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" 2>/dev/null && pwd || echo "")"
fi
LOCAL_BIN="${SCRIPT_DIR:+$SCRIPT_DIR/bin/lynterminal.gz}"

if [ -n "$LOCAL_BIN" ] && [ -f "$LOCAL_BIN" ]; then
    echo -e "${GREEN}==>${RESET} Extracting local release bundle: $LOCAL_BIN"
    gzip -t "$LOCAL_BIN"
    gzip -dc "$LOCAL_BIN" > "$TARGET_BIN"
else
    echo -e "${BLUE}==>${RESET} Downloading latest release binary from GitHub Releases (${LATEST_TAG})..."
    curl -fSL "https://github.com/${REPO}/releases/download/${LATEST_TAG}/lynterminal.gz" -o "$TEMP_DIR/lynterminal.gz"
    gzip -t "$TEMP_DIR/lynterminal.gz"
    if ! curl -fsSL --max-time 8 "https://github.com/${REPO}/releases/download/${LATEST_TAG}/SHA256SUMS.txt" -o "$TEMP_DIR/SHA256SUMS.txt" 2>/dev/null; then
        echo -e "${RED}Error: Failed to download required SHA256SUMS.txt for ${LATEST_TAG}.${RESET}"
        exit 1
    fi
    EXPECTED_SHA=$(awk -v name="lynterminal.gz" '{ f=$2; sub(/^\.\//, "", f); if (f == name) { print tolower($1); exit } }' "$TEMP_DIR/SHA256SUMS.txt")
    if [ -z "$EXPECTED_SHA" ]; then
        echo -e "${RED}Error: Missing SHA256 checksum entry for lynterminal.gz.${RESET}"
        exit 1
    fi
    ACTUAL_SHA=""
    if command -v sha256sum >/dev/null 2>&1; then
        ACTUAL_SHA=$(sha256sum "$TEMP_DIR/lynterminal.gz" | awk '{print tolower($1)}')
    elif command -v shasum >/dev/null 2>&1; then
        ACTUAL_SHA=$(shasum -a 256 "$TEMP_DIR/lynterminal.gz" | awk '{print tolower($1)}')
    else
        echo -e "${RED}Error: Neither sha256sum nor shasum available to verify checksum.${RESET}"
        exit 1
    fi
    if [ "$EXPECTED_SHA" != "$ACTUAL_SHA" ]; then
        echo -e "${RED}Error: SHA256 mismatch for lynterminal.gz (expected ${EXPECTED_SHA}, got ${ACTUAL_SHA}).${RESET}"
        exit 1
    fi
    echo -e "${GREEN}==>${RESET} SHA256 checksum verified."
    gzip -dc "$TEMP_DIR/lynterminal.gz" > "$TARGET_BIN"
fi

chmod +x "$TARGET_BIN"

# 4. Install & Deploy Binary
echo -e "${BLUE}==>${RESET} ${BOLD}Step 3: Applying updated binary...${RESET}"
mkdir -p "$HOME/.local/bin"
# Unlink existing binary first to avoid ETXTBSY on running executable
rm -f "$HOME/.local/bin/lynterminal" "$HOME/.local/bin/lyndesk" 2>/dev/null || true
install -Dm755 "$TARGET_BIN" "$HOME/.local/bin/lynterminal"

if command -v sudo >/dev/null 2>&1 && sudo -n true 2>/dev/null; then
    sudo rm -f /usr/local/bin/lynterminal /usr/local/bin/lyndesk 2>/dev/null || true
    sudo install -Dm755 "$TARGET_BIN" /usr/local/bin/lynterminal 2>/dev/null || true
fi

# 5. Refresh Desktop Shortcut
if [ -n "$SCRIPT_DIR" ] && [ -f "$SCRIPT_DIR/public/lynterminal.desktop" ]; then
    sed -e "s|^Icon=.*|Icon=$HOME/.local/share/icons/hicolor/512x512/apps/lynterminal.png|" \
        -e "s|^Exec=.*|Exec=$HOME/.local/bin/lynterminal|" "$SCRIPT_DIR/public/lynterminal.desktop" > "$HOME/.local/share/applications/lynterminal.desktop"
    chmod 644 "$HOME/.local/share/applications/lynterminal.desktop"
    rm -f "$HOME/.local/share/applications/lyndesk.desktop" 2>/dev/null || true
fi

echo -e "\n${BOLD}${GREEN}✔ LynTerminal updated successfully to ${LATEST_TAG}!${RESET}"
echo -e "Your local database at ${DB_FILE} was kept strictly intact."
echo -e "Launch LynTerminal via desktop menu or run '${BOLD}lynterminal${RESET}' in your terminal.\n"
