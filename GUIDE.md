# LynTerminal — Simple Guide, Rules & Copy-Paste Commands (Linux + Windows)

## Project Info & Principles
- **App:** LynTerminal POS (`v1.8.2` Windows India INR GST/Non-GST, `v1.7.6` Linux Free Community)
- **Repo:** `https://github.com/chronoarchon/LynTerminal.git`
- **Maintainer:** `@chronoarchon` (WinterShogun Tech • MSME: `UDYAM-KR-12-0076758`)
- **Stack:** Rust (`src-tauri/`), Tauri v2, React + TypeScript + Tailwind (`src/`), Local SQLite WAL
- **Rules for AI & Developers:**
  - Keep everything **100% offline-first** with zero telemetry.
  - Never commit secrets, `.env`, or `lynterminal.key`.
  - Keep diffs minimal and clean (`tsc --noEmit`, `bun test`, `cargo test`, `cargo clippy -- -D warnings` must pass).
  - Never break pre-update SQLite backups or Minisign/Ed25519 signature checks.

---

## SQLite Database Paths
- **Windows:** `%APPDATA%\com.lynterminal.app\lynterminal.db`
- **Linux:** `~/.local/share/com.lynterminal.app/lynterminal.db`

---

## Linux Setup & Commands (Ubuntu / Debian / Mint / Fedora)

### 1. Install Prerequisites (Ubuntu / Debian / Mint)
```bash
sudo apt update && sudo apt install -y git curl unzip build-essential libssl-dev libgtk-3-dev libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev
curl -fsSL https://bun.sh/install | bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

### 2. Clone, Run & Test
```bash
git clone https://github.com/chronoarchon/LynTerminal.git
cd LynTerminal
bun install

# Run desktop app locally
bun run tauri dev

# Run checks & tests
bunx tsc --noEmit
bun test
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml -- -D warnings

# Build Linux packages (.deb / .rpm)
bun run tauri build
```

---

## Windows Setup & Commands (PowerShell)

### 1. Install Prerequisites
```powershell
winget install --id Git.Git -e
winget install --id GitHub.cli -e
winget install --id Rustlang.Rustup -e
powershell -c "irm bun.sh/install.ps1 | iex"
```

### 2. Clone, Run & Test
```powershell
git clone https://github.com/chronoarchon/LynTerminal.git
cd LynTerminal
bun install

# Run desktop app locally
bun run tauri dev

# Run checks & tests
bunx tsc --noEmit
bun test
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml -- -D warnings

# Build Windows installer (.exe / .msi)
bun run tauri build
```

---

## Release & Backup CLI (`wsadmin-lynterminal-diablo`)
For 10-stage QA, signed releases, DB snapshots, and new-laptop logins:
```bash
git clone https://github.com/chronoarchon/wsadmin-lynterminal-diablo.git
cd wsadmin-lynterminal-diablo
bun wsadmin-lynterminal-diablo.ts
```
