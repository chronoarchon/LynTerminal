# LynTerminal

LynTerminal is an offline desktop business OS and point-of-sale (POS) terminal built for shops, retail counters, and wholesale businesses. It combines fast counter billing, inventory management, customer credit ledgers, and Indian GST tax invoicing in a single local application.

All data is stored locally in an embedded SQLite database on your computer. It requires no cloud connection, no recurring subscriptions, and sends zero telemetry.

Built with **Tauri v2**, **Rust**, **React 19**, and **SQLite (WAL mode)**.

---

## 📦 Installation

### 1-Line Universal Windows Installer (Windows 10 / 11)
Open PowerShell and run:

```powershell
irm https://raw.githubusercontent.com/chronoarchon/LynTerminal/main/install.ps1 | iex
```

Or download [`lynterminal_1.7.5_x64-setup.exe`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.5/lynterminal_1.7.5_x64-setup.exe), [`lynterminal_1.7.5_x64_en-US.msi`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.5/lynterminal_1.7.5_x64_en-US.msi), or double-click [`install.cmd`](install.cmd).

---

### macOS Universal Installer (Apple Silicon M1–M4 & Intel x86_64)
Download [`lynterminal_1.7.5_universal.dmg`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.5/lynterminal_1.7.5_universal.dmg) (7-day free trial, identical lifetime pricing and features as Windows):

1. Open `lynterminal_1.7.5_universal.dmg` and drag **`lynterminal`** into **Applications**.
2. First launch (ad-hoc signed): **Control-click (Right-click) &rarr; Open** (or **System Settings &rarr; Privacy & Security &rarr; Open Anyway**).
3. Activate anytime with the same offline `LYN-COMM-...` perpetual key (`₹1,999 INR` / `$49 USD`).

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

### Distribution Packages (v1.7.5)

| Platform / Distribution | Package | License & Trial | Install / Launch |
| :--- | :--- | :--- | :--- |
| **Windows 10/11 (x64 NSIS)** | [`lynterminal_1.7.5_x64-setup.exe`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.5/lynterminal_1.7.5_x64-setup.exe) | 7-Day Trial &bull; ₹1,999 / $49 Lifetime | Run setup or `install.ps1` |
| **Windows 10/11 (x64 MSI)** | [`lynterminal_1.7.5_x64_en-US.msi`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.5/lynterminal_1.7.5_x64_en-US.msi) | 7-Day Trial &bull; ₹1,999 / $49 Lifetime | Double-click `.msi` installer |
| **macOS Universal (`arm64` + `x86_64`)** | [`lynterminal_1.7.5_universal.dmg`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.5/lynterminal_1.7.5_universal.dmg) | 7-Day Trial &bull; ₹1,999 / $49 Lifetime | Drag `lynterminal.app` to Applications |
| **Ubuntu / Debian / Linux Mint** | [`lynterminal_1.7.5_amd64.deb`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.5/lynterminal_1.7.5_amd64.deb) | Free Community Forever | `sudo apt install ./lynterminal_1.7.5_amd64.deb` |
| **Fedora / RHEL / openSUSE** | [`lynterminal-1.7.5-1.x86_64.rpm`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.5/lynterminal-1.7.5-1.x86_64.rpm) | Free Community Forever | `sudo dnf install ./lynterminal-1.7.5-1.x86_64.rpm` |
| **Universal Linux Binary** | [`lynterminal.gz`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.5/lynterminal.gz) | Free Community Forever | `gzip -dc lynterminal.gz > lynterminal && chmod +x lynterminal && ./lynterminal` |
| **Checksums** | [`SHA256SUMS.txt`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.5/SHA256SUMS.txt) | Verification Manifest | `sha256sum -c SHA256SUMS.txt` |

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

- **Indian GST Billing (Rule 46 & 48)**:
  - Automatic tax calculation: Intra-state (CGST + SGST) and Inter-state (IGST).
  - Itemized HSN/SAC codes and GSTIN verification.
  - Multi-copy bill prints: Original for Recipient, Duplicate for Transporter, Triplicate for Supplier.
  - Statutory report generation for GSTR-1 and GSTR-3B.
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

# Build release packages (.deb/.rpm on Linux, .exe/.msi on Windows, .dmg/.app on macOS)
bun run tauri build
```

Database files are stored locally at:
- **Linux**: `~/.local/share/com.lynterminal.app/lynterminal.db`
- **macOS**: `~/Library/Application Support/com.lynterminal.app/lynterminal.db`
- **Windows**: `%APPDATA%\lynterminal\lynterminal.db`

---

## License

LynTerminal is licensed under the **LynTerminal Software License**:
- **Linux**: Free Community Edition for personal, retail, and commercial business operations.
- **Windows & macOS**: Include a full 7-day evaluation trial, followed by a single perpetual commercial license (`₹1,999 INR` / `$49 USD`) from [wintershogun.tech/pricing](https://wintershogun.tech/pricing).
- **Commercial Use & Redistribution**: You may not resell, sublicense, or distribute modified copies for commercial gain.
- **Contributions**: LynTerminal is maintained exclusively by `@chronoarchon`. External pull requests are not accepted.

See the [LICENSE](LICENSE) file for complete details.
