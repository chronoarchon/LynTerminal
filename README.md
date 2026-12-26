<div align="center">

<img src="https://wintershogun.tech/brand/lynterminal-banner.png" alt="LynTerminal" width="100%" />

<br />

<img src="https://wintershogun.tech/brand/lynterminal-logo.svg" alt="LynTerminal logo" width="64" height="64" />

# LynTerminal

**Offline desktop POS, inventory, and accounting. Built with Rust, Tauri v2, React 19, and SQLite.**

No cloud account. No monthly subscription. No telemetry leaving your counter PC.

[![Release](https://img.shields.io/badge/release-v1.8.7-111318?style=flat-square)](https://github.com/chronoarchon/LynTerminal/releases/tag/v1.8.7)
[![Windows](https://img.shields.io/badge/Windows-10%2F11%20x64-0071e3?style=flat-square)](https://github.com/chronoarchon/LynTerminal/releases/download/v1.8.7/lynterminal_1.8.7_x64-setup.exe)
[![Linux](https://img.shields.io/badge/Linux-Free%20Edition-16a34a?style=flat-square)](https://lynterminal.wintershogun.tech/install.sh)
[![License](https://img.shields.io/badge/license-Source--Available-dc2626?style=flat-square)](LICENSE)

[Website](https://lynterminal.wintershogun.tech) · [Releases](https://github.com/chronoarchon/LynTerminal/releases/tag/v1.8.7) · [Windows License](https://wintershogun.tech/pricing) · [Report a Bug](https://github.com/chronoarchon/LynTerminal/issues)

</div>

---

> *"Your shop's ledger should still open when the internet dies, the SaaS shuts down, or you stop paying rent to read your own invoices."*

I wrote LynTerminal because most retail billing apps force the same bad trade: either trust a vendor's cloud with every sale you ever make, or pay a yearly fee just to keep printing receipts.

LynTerminal skips the cloud. It writes straight to a local SQLite database in WAL mode on your own drive. Your counter stays fast on modest hardware, your bills print even with the router unplugged, and the source code is right here in the open so any developer can read what it actually does before installing it.

---

## Why people pick it

- **Runs fully offline.** Sales, stock movements, customer credit (Udhaar), loans, and reports work without an internet connection.
- **Fast on older shop PCs.** Rust backend + Tauri v2 instead of a heavy bundled Chromium runtime. Cold starts feel like a native desktop tool, not a web page pretending to be one.
- **Honest data ownership.** One plain SQLite file you can copy, inspect, or back up yourself. No vendor lock-in, no hidden sync agent, no outbound analytics.
- **Built for real Indian counters.** Handles CGST/SGST/IGST, HSN/SAC, Rule 46 invoices, GSTR-1 and GSTR-3B summaries, No-GST billing, Udhaar credit recovery, godown transfers, and 58mm/80mm ESC/POS thermal printers.
- **Inspectable source.** Every line of Rust, SQL, and TypeScript is readable right in this repo. You do not have to take "zero telemetry" on faith.

---

## Install (v1.8.7)

### Windows 10 / 11 (x64)

PowerShell:
```powershell
irm https://raw.githubusercontent.com/chronoarchon/LynTerminal/main/install.ps1 | iex
```

Direct download from [v1.8.7 Releases](https://github.com/chronoarchon/LynTerminal/releases/tag/v1.8.7):
- [`lynterminal_1.8.7_x64-setup.exe`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.8.7/lynterminal_1.8.7_x64-setup.exe)
- [`SHA256SUMS.txt`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.8.7/SHA256SUMS.txt)

Windows includes a 7-day trial. After that, it uses a one-time single-PC commercial license (`₹1,999`, verified offline with an Ed25519 certificate) from [wintershogun.tech/pricing](https://wintershogun.tech/pricing).

### Linux (free for personal and business use)

Works on Ubuntu, Debian, Fedora, Arch, Manjaro, openSUSE, and other standard x86_64 distros:
```bash
curl -fsSL https://lynterminal.wintershogun.tech/install.sh | bash
```

Packages:

| Platform | File | Install |
| :--- | :--- | :--- |
| Windows 10/11 (x64) | [`lynterminal_1.8.7_x64-setup.exe`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.8.7/lynterminal_1.8.7_x64-setup.exe) | Run installer |
| Ubuntu / Debian | [`lynterminal_1.8.7_amd64.deb`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.8.7/lynterminal_1.8.7_amd64.deb) | `sudo apt install ./lynterminal_1.8.7_amd64.deb` |
| Fedora / RHEL / openSUSE | [`lynterminal-1.8.7-1.x86_64.rpm`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.8.7/lynterminal-1.8.7-1.x86_64.rpm) | `sudo dnf install ./lynterminal-1.8.7-1.x86_64.rpm` |
| Standalone binary | [`lynterminal.gz`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.8.7/lynterminal.gz) | `gzip -dc lynterminal.gz > lynterminal && chmod +x lynterminal && ./lynterminal` |

Linux uninstall:
```bash
curl -fsSL https://lynterminal.wintershogun.tech/uninstall.sh | bash
# Pass --purge if you also want local SQLite data removed
curl -fsSL https://lynterminal.wintershogun.tech/uninstall.sh | bash -s -- --purge
```

---

## What's inside

- Counter POS with barcode scanning, keyboard shortcuts, hold/recall bills, split payments (Cash, UPI, Card, Bank), and raw ESC/POS printing (58mm, 80mm, A4).
- Creditors and Udhaar ledger with partial/full settlements, automatic Cash/Bank posting, shareable PNG receipts, and payment reminder messages.
- Inventory and multi-godown stock tracking with inter-godown transfers, low-stock warnings, and Excel-safe CSV exports.
- Cash drawer, multiple bank accounts, contra transfers, recurring expenses, and business loan tracking (principal, interest, drawdowns).
- Staff attendance, advances, overtime, deductions, monthly payroll totals, and printable PNG salary slips.
- Indian GST calculation (CGST/SGST/IGST), GSTIN validation, and GSTR-1 / GSTR-3B summaries. E-invoice IRN generation and portal filing happen outside the app, and you should always verify tax figures with your accountant before filing.
- Signed in-app updates that snapshot your SQLite database before restarting.

---

## Keyboard shortcuts

| Key | Action |
| :--- | :--- |
| `F1` | Accounting Hub |
| `F2` | POS Register |
| `F4` | Record Expense |
| `F6` | Customer Credit Ledger |
| `F8` | GST POS Billing |
| `F9` | Invoices and Orders |
| `Ctrl / Cmd + 1..0` | Switch main tabs |
| `Ctrl / Cmd + L` | Lock screen |
| `Ctrl / Cmd + V` | Paste store logo or receipt image |

---

## Build from source (for inspection and personal use)

Requirements: Rust 1.80+, Bun 1.2+ (or Node 20+). On Linux you also need `webkit2gtk-4.1`, `gtk3`, and `build-essential` / `base-devel`.

```bash
git clone https://github.com/chronoarchon/LynTerminal.git
cd LynTerminal
bun install
bun run tauri dev
bun run tauri build
```

Where your data lives:
- Windows: `%APPDATA%\com.lynterminal.app\lynterminal.db`
- Linux: `~/.local/share/com.lynterminal.app/lynterminal.db`

---

## License

LynTerminal uses a **strict source-available license** maintained solely by **WinterShogun Tech (`@chronoarchon`)** (`UDYAM-KR-12-0076758`).

- **Inspect the code:** Anyone is welcome to read and audit this repository to verify how it handles data, math, and security.
- **No external commits:** Only `@chronoarchon` maintains and commits to this repository. Pull requests are not accepted.
- **Personal use vs commercial code reuse:** You may run the official **Linux** release for free (personal or business use). You may run the **Windows** release with a valid single-PC license from [wintershogun.tech/pricing](https://wintershogun.tech/pricing). You may **not** copy, reuse, repackage, resell, sublicense, or build commercial/competing products from this source code without written permission.
- **No warranty:** Provided as-is. Keep off-device backups of your SQLite file and double-check statutory GST filings before submitting.

Read the full terms in [LICENSE](LICENSE) and [src-tauri/nsis/EULA.txt](src-tauri/nsis/EULA.txt).

---

## Other projects from WinterShogun Tech

- **[BlockVault](https://github.com/chronoarchon/blockvault)** — Free GPLv3 offline file and folder encryption in Rust.
- **[LynDesk](https://github.com/chronoarchon/lyndesk)** — Offline desktop notes, tasks, alarms, and goal tracker.
