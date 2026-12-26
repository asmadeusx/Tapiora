# Архитектура Tapiora

## Обзор

Tapiora — монолитное веб-приложение:

| Компонент | Технология | Назначение |
| --- | --- | --- |
| `backend` | Rust, axum, sqlx | REST API `/api/v1/...`, миграции, healthcheck, воркер email-очереди |
| `postgres` | PostgreSQL 16 | Основное хранилище |
| `caddy` | Caddy 2 | Reverse proxy, TLS (internal CA), статика фронтенда |
| `backup` | Alpine + pg_dump + rsync | Резервные копии и ротация |
| `frontend` | SvelteKit (SPA, adapter-static) | Mobile-first UI, собирается в статику |

## Слои backend

- `src/api/` — HTTP-обработчики, маршрутизация, формат ошибок.
- `src/application/` — сценарии использования.
- `src/domain/` — сущности и инварианты.
- `src/infra/` — конфигурация, БД, внешние интеграции.

## Сетевая схема

- Наружу опубликован только Caddy (80/443).
- `backend` и `postgres` доступны только внутри Docker-сети.
- Статика фронтенда монтируется в Caddy из `/opt/tapiora/static`.

## Контракт API

- Списки: `{ "data": [...], "meta": { "page": 1, "per_page": 50, "total": 123 } }`
- Единичные: `{ "data": { ... } }`
- Ошибки: `{ "error": { "code": "...", "message": "..." } }`
- Healthcheck: `/healthz` (liveness), `/readyz` (readiness, проверка БД).
- Setup: `/api/setup/status`, `/api/setup/init`.

## Текущее состояние (Срез 0)

Реализованы каркас backend, миграция №1 (`users`, `settings`), заглушки фронтенда `/` и `/setup`, конфигурации деплоя и CI/CD.
