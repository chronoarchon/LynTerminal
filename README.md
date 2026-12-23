# LynTerminal

LynTerminal is an offline desktop POS and shop-management app. It handles counter billing, inventory, customer credit (Udhaar), business loans, staff payroll, and Indian GST invoicing, with everything saved locally in SQLite.

I built it because most billing tools either lock your shop data in the cloud or charge a yearly fee just to keep printing receipts. LynTerminal runs on your own machine with no internet required and no telemetry.

- **Windows (`v1.8.2`, India INR):** Runs in INR with Indian GST (CGST/SGST/IGST, HSN/SAC, Rule 46 invoices, GSTR-1 and GSTR-3B) or No-GST mode. Includes a 7-day trial, then a one-time single-PC commercial license (`₹1,999` non-GST receipt) bound with an offline Ed25519 certificate. Includes **Creditors & Receipts** (with PNG receipts & friendly payment reminders), **Notifications & Reminders**, **Staff Salary Slips**, and a **signed in-app updater** that backs up your database before restarting.
- **Linux (`v1.7.6`, Community Edition):** Free to use with multi-currency support (`INR`, `USD`, `EUR`, `GBP`, `JPY`, and more) and configurable tax defaults.

Built with **Tauri v2**, **Rust**, **React 19**, and **SQLite (WAL mode)**.

---

## Install

### Windows (10 / 11)
Run this in PowerShell:

```powershell
irm https://raw.githubusercontent.com/chronoarchon/LynTerminal/main/install.ps1 | iex
```

Or grab the installer directly from [v1.8.2 Releases](https://github.com/chronoarchon/LynTerminal/releases/tag/v1.8.2):
- [`lynterminal_1.8.2_x64-setup.exe`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.8.2/lynterminal_1.8.2_x64-setup.exe)
- [`SHA256SUMS.txt`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.8.2/SHA256SUMS.txt)

### Linux (Free Community Edition)
Works on Ubuntu, Debian, Fedora, Arch, Manjaro, openSUSE, and most standard distros:

```bash
curl -fsSL https://lynterminal.wintershogun.tech/install.sh | bash
```

Mirrors if needed:
```bash
curl -fsSL https://raw.githubusercontent.com/chronoarchon/LynTerminal/main/install.sh | bash
```

### Packages

| Platform | File | Notes |
| :--- | :--- | :--- |
| **Windows 10/11 (x64, `v1.8.2`)** | [`lynterminal_1.8.2_x64-setup.exe`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.8.2/lynterminal_1.8.2_x64-setup.exe) | 7-day trial, then `₹1,999` one-time Windows license |
| **Ubuntu / Debian (`v1.7.6`)** | [`lynterminal_1.7.6_amd64.deb`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.6/lynterminal_1.7.6_amd64.deb) | `sudo apt install ./lynterminal_1.7.6_amd64.deb` |
| **Fedora / RHEL / openSUSE (`v1.7.6`)** | [`lynterminal-1.7.6-1.x86_64.rpm`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.6/lynterminal-1.7.6-1.x86_64.rpm) | `sudo dnf install ./lynterminal-1.7.6-1.x86_64.rpm` |
| **Linux Standalone (`v1.7.6`)** | [`lynterminal.gz`](https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.6/lynterminal.gz) | `gzip -dc lynterminal.gz > lynterminal && chmod +x lynterminal && ./lynterminal` |

### Uninstall (Linux)
```bash
curl -fsSL https://lynterminal.wintershogun.tech/uninstall.sh | bash
# Also delete local database files:
curl -fsSL https://lynterminal.wintershogun.tech/uninstall.sh | bash -s -- --purge
```

---

## What It Does

- **Counter POS & Thermal Printing:** Barcode scanner support, keyboard shortcuts, split payments (Cash, Card, UPI, Bank), Hold/Recall bills, and raw ESC/POS printing (58mm, 80mm, or A4).
- **Creditors & Receipts:** Dedicated ledger for buyers on credit. Record partial or full payments, deduct them from the main ledger and Cash/Bank automatically, and generate shareable PNG receipts or friendly payment reminders.
- **Inventory & Godowns:** Track stock across warehouses, move stock between godowns, get low-stock alerts, and export inventory sheets to Excel-safe CSV.
- **Cash, Banks & Loans:** Manage drawer cash, multiple bank accounts, contra transfers, recurring bills, and business loans (principal, interest, and drawdowns).
- **Staff & Payroll:** Attendance check-ins, monthly payroll KPIs, advances/deductions, overtime/bonuses, and printable PNG salary slips.
- **Indian GST Reports:** Auto-calculates CGST, SGST, and IGST, checks GSTINs, and prepares GSTR-1 and GSTR-3B summaries (note: e-invoice IRN generation and portal filing are done outside the app).
- **Notifications & Updates:** Header alerts for low stock, pending buyer credit, and custom reminders, plus signed in-app updates that snapshot your database first.

---

## Shortcuts

| Key | Action |
| :--- | :--- |
| **F2** | POS Register |
| **F8** | GST POS Billing |
| **F1** | Accounting Hub |
| **F4** | Record Expense |
| **F6** | Customer Credit Ledger |
| **F9** | Invoices & Orders |
| **Ctrl / Cmd + 1..0** | Switch main tabs (Dashboard through Settings) |
| **Ctrl / Cmd + L** | Lock Screen |
| **Ctrl / Cmd + V** | Paste Store Logo or Receipt Image |

---

## Building From Source

You'll need **Rust 1.80+**, **Bun 1.2+** (or Node 20+), and on Linux `webkit2gtk-4.1`, `gtk3`, and `base-devel`.

```bash
git clone https://github.com/chronoarchon/LynTerminal.git
cd LynTerminal
bun install
bun run tauri dev    # run locally
bun run tauri build  # build installer packages
```

Local SQLite database paths:
- **Windows:** `%APPDATA%\com.lynterminal.app\lynterminal.db`
- **Linux:** `~/.local/share/com.lynterminal.app/lynterminal.db`

---

## License & Terms

Published by **WinterShogun Tech** (MSME Udyam Reg: `UDYAM-KR-12-0076758`, Maintainer: `@chronoarchon`).

- **Linux:** Free Community Edition for personal, retail, and commercial use.
- **Windows (`v1.8.2`):** 7-day trial, then a single-PC commercial license from [wintershogun.tech/pricing](https://wintershogun.tech/pricing).
- **As-Is Warranty & Backups:** Provided strictly `"AS IS"` without warranties. Because everything lives offline on your own drive, you are solely responsible for keeping off-device SQLite backups and verifying tax/GST numbers with your accountant before filing.
- **Contributions:** External pull requests are not accepted ([CONTRIBUTING.md](CONTRIBUTING.md)).

Full terms live in [LICENSE](LICENSE) and [src-tauri/nsis/EULA.txt](src-tauri/nsis/EULA.txt).
