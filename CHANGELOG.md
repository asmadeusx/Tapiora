# Changelog

Все значимые изменения проекта Tapiora документируются в этом файле.
Формат основан на [Keep a Changelog](https://keepachangelog.com/ru/1.1.0/), версионирование — [SemVer](https://semver.org/lang/ru/).

## [Unreleased]

## [v0.1.0] - 2026-12-26

### Added

- Каркас репозитория: backend (Rust/axum/sqlx), frontend (SvelteKit), deploy, docs, CI/CD.
- Эндпоинты `/healthz`, `/readyz`, `/api/setup/status`.
- Миграция №1: таблицы `users`, `settings`.
- `docker-compose.yml` (backend, postgres, caddy, backup), `Caddyfile` (internal CA), `install.sh` (шаги 0–4 + resume), `backup.sh`.
- SvelteKit SPA с заглушками `/` и `/setup`.
- GitHub Actions: CI, release (multi-arch backend image + frontend bundle), GitHub Pages.
- `scripts/bump-version.ps1`, лендинг-заглушка, README, SECURITY, CHANGELOG.

[v0.1.0]: https://github.com/asmadeusx/tapiora/releases/tag/v0.1.0
