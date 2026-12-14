# LynTerminal

**LynTerminal** is an offline-first desktop business OS and point-of-sale (POS) terminal built for shops, retail counters, showrooms, and wholesale businesses. It combines fast counter billing, inventory & godown management, customer credit ledgers, business-loan tracking, and Indian GST tax invoicing in a single local application.

- **Windows Edition (`v1.7.21` — India Only):** Operates strictly in **INR (`₹`)** with the GST billing and reporting suite (CGST/SGST/IGST, HSN/SAC, Rule 46 invoices, GSTR-1 & GSTR-3B). Includes a 7-day evaluation trial followed by a single-PC perpetual commercial license (`₹1,999 INR` Non-GST receipt) bound via offline Ed25519 certificate.
- **Windows v1.7.21 updates:** Adds Hold / Park & Recall Bills in POS & GST POS, 1-click formula-safe Excel/CA CSV exports across Invoices, Inventory, Parties & Reports, and 1-click Udhaar payment reminder & bill summary copy. Smooths Settings scrolling and tab switching, enforces backend App Lock across all mutating & export IPC commands, reconciles ex-tax P&L & historical GST snapshots accurately, and ensures atomic invoice & loan rollbacks. Optional delivery and custom service charges remain configurable with bill discounts. Delivery challans are not yet implemented.
- **Linux Community Edition (`v1.7.6` — Free Forever):** 100% free and unrestricted with full global multi-currency support (`INR`, `USD`, `EUR`, `GBP`, `JPY`, etc.) and regional tax defaults.

All business data stays locally in an embedded SQLite (WAL) database on your computer — zero cloud dependency, zero subscriptions, and zero telemetry.

Built with **Tauri v2**, **Rust**, **React 19**, and **SQLite (WAL mode)**.

---

## 📦 Installation

### 1-Line Universal Windows Installer (Windows 10 / 11)
Open PowerShell and run:

```powershell
irm https://raw.githubusercontent.com/chronoarchon/LynTerminal/main/install.ps1 | iex
```

Or download [`lynterminal_1.7.21_x64-setup.exe`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.21/lynterminal_1.7.21_x64-setup.exe), [`lynterminal_1.7.21_x64_en-US.msi`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.21/lynterminal_1.7.21_x64_en-US.msi), or double-click [`install.cmd`](install.cmd).

---

### 1-Line Universal Linux Installer (Free Community Edition)
Installs LynTerminal on any Linux distribution (Ubuntu, Debian, Fedora, Arch, Manjaro, openSUSE, etc.):

```bash
curl -fsSL https://lynterminal.wintershogun.tech/install.sh | bash
```

> **Fallback Mirrors:**
> ```bash
> # Direct GitHub Release Script
> curl -fsSL https://raw.githubusercontent.com/chronoarchon/LynTerminal/main/install.sh | bash
>
> # Global CDN Mirror
> curl -fsSL https://cdn.jsdelivr.net/gh/chronoarchon/LynTerminal@main/install.sh | bash
> ```

---

### Distribution Packages

| Platform / Distribution | Package | Edition & License | Install / Launch |
| :--- | :--- | :--- | :--- |
| **Windows 10/11 (x64 NSIS — `v1.7.21`)** | [`lynterminal_1.7.21_x64-setup.exe`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.21/lynterminal_1.7.21_x64-setup.exe) | India INR/GST &bull; 7-Day Trial &bull; ₹1,999 INR Lifetime | Run setup or `install.ps1` |
| **Windows 10/11 (x64 MSI — `v1.7.21`)** | [`lynterminal_1.7.21_x64_en-US.msi`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.21/lynterminal_1.7.21_x64_en-US.msi) | India INR/GST &bull; 7-Day Trial &bull; ₹1,999 INR Lifetime | Double-click `.msi` installer |
| **Windows Checksums (`v1.7.21`)** | [`SHA256SUMS.txt`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.21/SHA256SUMS.txt) | Verification Manifest | `certutil -hashfile ... SHA256` |
| **Ubuntu / Debian / Linux Mint (`v1.7.6`)** | [`lynterminal_1.7.6_amd64.deb`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.6/lynterminal_1.7.6_amd64.deb) | Free Community Forever (Multi-Currency) | `sudo apt install ./lynterminal_1.7.6_amd64.deb` |
| **Fedora / RHEL / openSUSE (`v1.7.6`)** | [`lynterminal-1.7.6-1.x86_64.rpm`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.6/lynterminal-1.7.6-1.x86_64.rpm) | Free Community Forever (Multi-Currency) | `sudo dnf install ./lynterminal-1.7.6-1.x86_64.rpm` |
| **Universal Linux Binary (`v1.7.6`)** | [`lynterminal.gz`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.6/lynterminal.gz) | Free Community Forever (Multi-Currency) | `gzip -dc lynterminal.gz > lynterminal && chmod +x lynterminal && ./lynterminal` |
| **Linux Checksums (`v1.7.6`)** | [`SHA256SUMS.txt`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.6/SHA256SUMS.txt) | Verification Manifest | `sha256sum -c SHA256SUMS.txt` |

---

### Local Installation (From Cloned Repo)
If you already have the repository on your machine:
```bash
./install.sh
```

---

### 🗑️ Uninstall Anytime

```bash
# 1-Line curl uninstaller:
curl -fsSL https://lynterminal.wintershogun.tech/uninstall.sh | bash

# To remove the application and purge all local databases:
curl -fsSL https://lynterminal.wintershogun.tech/uninstall.sh | bash -s -- --purge

# Or using the built-in system shortcut:
lynterminal-uninstall
# (or with data purge):
lynterminal-uninstall --purge
```

---

## Core Features

- **Fast POS Register**:
  - Quick barcode scanner support, product search, and hotkeys.
  - Cash tender calculator with instant change calculation.
  - Split tenders (Cash, Card, UPI, Bank Transfer).
  - Credit (Udhaar) sales with customer ledger linking.
  - Thermal slip (80mm) and standard A4 tax invoice formats.

- **Cash Drawer & Money Management**:
  - 1-click Contra Transfers (Cash to Bank, Bank to Cash).
  - Track drawer cash float, bank balances, and owner capital deposits.
  - Separate liquidity tracking for cash vs. bank payments.
  - Business loans with drawdowns, principal repayments, interest tracking, and cash/bank reconciliation.

- **Indian GST invoice preparation and reports**:
  - Automatic tax calculation: Intra-state (CGST + SGST) and Inter-state (IGST).
  - Itemized HSN/SAC codes and GSTIN verification.
  - Multi-copy bill prints: Original for Recipient, Duplicate for Transporter, Triplicate for Supplier.
  - GSTR-1 and GSTR-3B report preparation. IRN generation and return filing are not included; users must complete applicable portal filing.
  - XML voucher export for Statutory Accounting ERPs.

- **Customer & Supplier Ledgers (Parties)**:
  - Track receivables (Sundry Debtors) and payables (Sundry Creditors).
  - Bill-by-bill settlements with partial payment support.
  - Overdue aging breakdowns (0–30, 31–60, 61–90, 90+ days).

- **Inventory & Warehouse Tracking**:
  - Stock levels with godown/warehouse transfers.
  - Low stock alerts and automated purchase order drafts.
  - Printable shelf price tags with SKU barcodes.
  - Audit history for all stock movements.

- **Daily Reports & Shifts**:
  - Daybook for daily cash inflow and outflow.
  - End-of-shift Z-Report register reconciliation.
  - Real-time Profit & Loss (P&L) summary.

---

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| **F2** | Open POS Register |
| **F8** | Open GST Billing POS |
| **F1** | Open Accounting Hub |
| **F4** | Record Store Expense |
| **F6** | Customer Credit Ledger |
| **F9** | Invoices & Orders |
| **Ctrl / ⌘ + 1** | Dashboard |
| **Ctrl / ⌘ + 2** | Register |
| **Ctrl / ⌘ + 3** | Inventory |
| **Ctrl / ⌘ + 4** | Customers & Vendors |
| **Ctrl / ⌘ + 5** | Invoices |
| **Ctrl / ⌘ + 6** | Expenses |
| **Ctrl / ⌘ + 7** | Staff & Payroll |
| **Ctrl / ⌘ + 8** | Financial Reports |
| **Ctrl / ⌘ + 9** | Audit Log |
| **Ctrl / ⌘ + 0** | Settings |
| **Ctrl / ⌘ + L** | Lock Screen |
| **Ctrl / ⌘ + V** | Paste Store Logo / Receipt Image |

---

## Building From Source

### Prerequisites
- **Rust**: 1.80+ (`rustup`)
- **Bun**: 1.2+ (or Node.js 20+)
- **Linux Packages**: `webkit2gtk-4.1`, `gtk3`, `base-devel`

### Build Steps
```bash
# Clone the repository
git clone https://github.com/chronoarchon/LynTerminal.git
cd LynTerminal

# Install dependencies
bun install

# Run in desktop development mode
bun run tauri dev

# Build release packages (.deb/.rpm on Linux, .exe/.msi on Windows)
bun run tauri build
```

Database files are stored locally at:
- **Linux**: `~/.local/share/com.lynterminal.app/lynterminal.db`
- **Windows**: `%APPDATA%\lynterminal\lynterminal.db`

---

## License & Legal Disclaimer

LynTerminal is published by **WinterShogun Tech** (MSME Udyam Reg: `UDYAM-KR-12-0076758`, Maintainer: `@chronoarchon`) under the **LynTerminal Software License** & NSIS [EULA](src-tauri/nsis/EULA.txt):
- **Linux (`v1.7.6`):** Free Community Edition for personal, retail, and commercial operations with multi-currency support.
- **Windows (`v1.7.21` — India Only):** Includes a 7-day evaluation trial, followed by a single-PC perpetual commercial license (`₹1,999 INR`, Non-GST commercial receipt) from [wintershogun.tech/pricing](https://wintershogun.tech/pricing), locked strictly to INR (`₹`) and India GST ledgers. The software prepares invoices and reports but does not generate IRNs or file GST returns.
- **"AS IS" & Limitation of Liability:** The software is provided strictly **"AS IS" and "AS AVAILABLE"** without warranties of any kind. WinterShogun Tech is not liable for software bugs, local SQLite corruption/data loss, hardware/printer failures, business losses, or statutory/GST penalties. Users bear **100% sole responsibility** for off-device database backups and CA/tax verification prior to filing statutory returns.
- **Commercial Use & Redistribution:** You may not resell, sublicense, or distribute modified copies for commercial gain. External pull requests are not accepted.

See [LICENSE](LICENSE) and [src-tauri/nsis/EULA.txt](src-tauri/nsis/EULA.txt) for complete terms.
