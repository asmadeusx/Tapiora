# Tapiora

[Русский](README.md) | **English**

> IT asset management system with QR labels, hierarchical locations, and a mobile-first UI. Rust + PostgreSQL + SvelteKit.

[![CI](https://github.com/asmadeusx/tapiora/actions/workflows/ci.yml/badge.svg)](https://github.com/asmadeusx/tapiora/actions/workflows/ci.yml)
![Version](https://img.shields.io/badge/version-v1.2.1)
![License](https://img.shields.io/badge/license-MIT-green)

**Version:** v1.2.1 (stable) · [GitHub Releases](https://github.com/asmadeusx/tapiora/releases) · [Landing page](https://asmadeusx.github.io/tapiora/)

## Features

### Asset management
- **Assets:** filterable list (type, status, recursive location, employee, department, warranty, search), sorting, 25/50/100 pagination, asset card, `/a/{code}` route.
- **Workflows:** assign to employee/department, return, send to repair, repair return, write off, move; full event and assignment history, terminal `written_off` state.
- **Locations:** single hierarchy "holding company → legal entity → office → room → department → workplace", cycle-safe moves, safe deactivation.
- **Employees:** search, sorting, pagination, department links, create/edit/deactivate.
- **Users and roles:** `admin`, `readonly`, `employee` (sees only own, department, and workplace-linked assets).
- **Licenses:** software registry (vendor, key, type, seats, expiration, asset/employee link), expiring filters 30/60/90 days, notifications.
- **Inventory:** sessions scoped by location, QR/manual scanning, found/missing/moved discrepancies, session closing, printable inventory list.
- **Attachments:** files on assets and locations (PDF, images, office docs, up to 10 MB) with preview and access control.
- **Custom `attrs`:** editable JSON fields for assets and locations.
- **Printable forms:** acceptance, transfer, write-off acts, inventory list, printable asset card.

### QR, search and UX
- **QR labels:** backend generation, thermal 58×40/70×40 and A4 3×8/4×6 sheets, selected-asset printing.
- **QR scanner:** built-in `@zxing/browser` (lazy-loaded chunk) with manual input fallback.
- **Global `Ctrl+K` search:** assets, employees, locations (inventory/serial number, full name).
- **Quick tabs and saved filters** for assets and reports, bulk operations (move, assign, write off, print labels).
- **Dashboard:** KPIs, section tiles, location tree, attention lists, recent events and charts by status, type, currency cost, top departments and warranty trend; minimal/detailed modes.
- **UI notifications:** bell with unread events (warranty, repair, licenses, backup), configurable thresholds and channels.
- **Interface:** glass glow theme, light/dark/system, RU/EN with lazy-loaded English dictionary, localized dates/numbers/currencies, toasts, confirmation modals, focus trap, ARIA, skip link, PWA manifest and responsiveness for mobile, FullHD and 2K.

### Reports and data exchange
- **Reports:** "Who has what", "What departments hold", "Expiring warranties", XLSX/CSV export and browser-print PDF.
- **CSV import:** assets and locations, dry-run preview, hierarchical location path resolution (`Office/Server room`), column templates.
- **1C/ERP integration:** asset export `/api/v1/integrations/1c/assets.csv`, 1C import with conflict preview.
- **API:** REST `/api/v1/*`, unified `{ data, meta }` / `{ data }` / `{ error: { code, message } }` responses, `Authorization: Bearer` API tokens.
- **Webhooks/Telegram:** notifications on write-off, move, repair and expiry events.
- **OIDC/LDAP SSO:** configured in the admin UI.
- **Scheduled reports:** daily/weekly summary and expiring warranty/license digest by email.

### Security and operations
- **CSRF protection:** synchronizer token (`X-CSRF-Token`) for session-cookie mutations with rotation on password change.
- **Caddy security headers:** CSP, `X-Content-Type-Options`, `X-Frame-Options`, `Referrer-Policy`, `Permissions-Policy`, `Cross-Origin-Opener-Policy`, HSTS.
- **Password policy:** top-1000/top-10k lists, minimum length, history, optional expiry with API lock until password change.
- **Sessions:** active sessions/devices with IP and User-Agent, revoke one or all other sessions.
- **Audit:** `/admin/audit` with user/entity/event/date filters; API action log.
- **Backups:** `pg_dump -Fc`, dump verification, AES-256 encryption, automatic restore drill, rotation, rsync and failure webhook.
- **Observability:** Prometheus `/metrics`, health dashboard `/admin/health`, `X-Request-Id` in responses and JSON logs, 5xx aggregation in DB and optional Sentry (`SENTRY_DSN`).
- **Dependencies:** `cargo audit` and `npm audit` in CI, Dependabot for Cargo/npm/Docker/GitHub Actions, GitHub Actions pinned by SHA and base images pinned by digest.
- **Operations:** resumable `install.sh`, `update.sh`, `uninstall.sh`, systemd unit, backup healthcheck, container CPU/memory limits and log rotation.

## Tech stack

- **Backend:** Rust (edition 2024), axum, sqlx, PostgreSQL 16, argon2, lettre, reqwest, rust_xlsxwriter
- **Frontend:** SvelteKit (SPA, adapter-static), Svelte 5, Vite, `@zxing/browser`, Playwright E2E
- **Deploy:** Docker Compose, Caddy (internal CA), PostgreSQL, backup container (Alpine)
- **CI/CD:** GitHub Actions, GHCR (multi-arch), GitHub Pages, Dependabot

## Project layout

```text
backend/      Rust API, sqlx code and tests
frontend/     SvelteKit SPA, Playwright E2E
migrations/   SQL migrations
deploy/       docker-compose.yml, Caddyfile, install/update/uninstall/backup
scripts/      bump-version.ps1
docs/         landing page and documentation (GitHub Pages)
```

## Quick start

### Server installation

Requirements: Debian/Ubuntu with root/sudo, Docker, at least 2 GB RAM, ports 80/443 open (or your own TLS mode).

```bash
curl -fsSL https://raw.githubusercontent.com/asmadeusx/tapiora/main/deploy/install.sh \
  | sudo bash -s -- --yes --base-url=https://tapiora.office --version=v1.2.1
```

The installer is resumable via `/opt/tapiora/.install-state.json`, generates secrets and `BACKUP_ENCRYPTION_KEY`, starts the containers, enables the systemd unit and verifies health checks.

After installation open the site and complete the first-run wizard (`/setup`).

### Update and uninstall

```bash
sudo /opt/tapiora/update.sh --yes --version=v1.2.1
sudo /opt/tapiora/uninstall.sh --yes          # keeps data
sudo /opt/tapiora/uninstall.sh --yes --purge  # removes /opt/tapiora completely
```

## Local development

### Backend

```bash
# PostgreSQL 16 must be running
export DATABASE_URL=postgres://tapiora:tapiora@localhost:5432/tapiora
cd backend
cargo run
```

Checks:

```bash
curl http://localhost:8080/healthz
curl http://localhost:8080/readyz
curl http://localhost:8080/metrics
curl http://localhost:8080/api/setup/status
```

### Frontend

```bash
cd frontend
npm install
npm run dev      # http://localhost:5173 (proxies /api to localhost:8080)
npm run check
npm run test
npm run build
npm run e2e      # Playwright E2E: requires running backend + preview
```

Install the browser once for E2E: `npx playwright install chromium`.

### Quality checks

```bash
cd backend && cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test --all-targets && cargo audit
cd frontend && npm run check && npm run test && npm run build && npm run e2e
```

## Configuration

Key `.env` parameters (details in [docs/deployment.md](docs/deployment.md)):

| Variable | Purpose |
| --- | --- |
| `VERSION` | Backend image release tag |
| `POSTGRES_PASSWORD` | PostgreSQL password |
| `PUBLIC_BASE_URL` | External application URL (QR codes, cookies, SSO) |
| `SITE_ADDR`, `DEFAULT_SNI` | Caddy site address and SNI |
| `BACKUP_CRON`, `BACKUP_KEEP`, `BACKUP_REMOTE` | Backup schedule, retention and rsync target |
| `BACKUP_ENCRYPTION_KEY` | Backup dump encryption key (generated by install/update) |
| `BACKUP_ALERT_WEBHOOK`, `BACKUP_DRILL` | Failure notification and restore drill |
| `BACKUP_STALE_HOURS` | Backup staleness threshold for health checks |
| `SENTRY_DSN` | Optional 5xx error forwarding to Sentry |
| `RUST_LOG`, `LOG_FORMAT` | Backend log level and format |

## Documentation

- [Architecture](docs/architecture.md)
- [Deployment, backup and restore](docs/deployment.md)
- [QR labels](docs/qr-labels.md)
- [Prototype](Tapiora_Prototype.md)
- [Landing page](https://asmadeusx.github.io/tapiora/)
- [Русский README](README.md)

## License

MIT — see [LICENSE](LICENSE).

## Icon attribution

- "Brain technology" icon by **Evergrowth**, part of *With icons Chrome Иконки*, licensed under **MIT License**. Source: <https://icon-icons.com/ru/icon/brain-technology/563914>. Files: `frontend/static/favicon.svg`, `frontend/static/icons/tapiora-512.png`, `docs/favicon.png`.
