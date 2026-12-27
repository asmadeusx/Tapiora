# Tapiora

**Русский** | [English](README_EN.md)

> IT-система учёта активов с QR-наклейками, иерархией локаций и мобильным интерфейсом. Rust + PostgreSQL + SvelteKit.

[![CI](https://github.com/asmadeusx/tapiora/actions/workflows/ci.yml/badge.svg)](https://github.com/asmadeusx/tapiora/actions/workflows/ci.yml)
![Version](https://img.shields.io/badge/version-v1.2.1)
![License](https://img.shields.io/badge/license-MIT-green)

**Версия:** v1.2.1 (stable) · [GitHub Releases](https://github.com/asmadeusx/tapiora/releases) · [Лендинг](https://asmadeusx.github.io/tapiora/)

## Возможности

### Учёт активов
- **Активы:** список с фильтрами (тип, статус, рекурсивная локация, сотрудник, отдел, гарантия, поиск), сортировкой, пагинацией 25/50/100, карточка актива, роут `/a/{code}`.
- **Сценарии:** выдать сотруднику/отделу, вернуть, в ремонт, из ремонта, списать, переместить; полная история событий и назначений, терминальный статус «списано».
- **Локации:** единое дерево «группа компаний → юрлицо → офис → кабинет → отдел → рабочее место», перемещение без циклов, безопасная деактивация.
- **Сотрудники:** поиск, сортировка, пагинация, привязка к отделам, создание/редактирование/деактивация.
- **Пользователи и роли:** `admin`, `readonly`, `employee` (видит только свои, отдельские и закреплённые за рабочим местом активы).
- **Лицензии:** реестр ПО (вендор, ключ, тип, места, срок действия, привязка к активу/сотруднику), фильтр истекающих 30/60/90 дней, уведомления.
- **Инвентаризация:** сессии по локации, QR-сканирование и ручной ввод, фиксация «найдено / не найдено / перемещено», закрытие сессии и печатная опись.
- **Вложения:** файлы у активов и локаций (PDF, изображения, офисные документы, до 10 МБ) с предпросмотром и разграничением доступа.
- **Атрибуты `attrs`:** настраиваемые JSON-поля для активов и локаций.
- **Печатные формы:** акты приёма-передачи, перемещения, списания, инвентаризационная опись, печатная карточка актива.

### QR, поиск и UX
- **QR-наклейки:** генерация на backend, термопринтер 58×40/70×40, A4-сетки 3×8 и 4×6, печать выбранных активов.
- **QR-сканер:** встроенный `@zxing/browser` (ленивый чанк) с fallback на ручной ввод.
- **Глобальный поиск `Ctrl+K`:** активы, сотрудники, локации (инвентарный/серийный номер, ФИО).
- **Быстрые вкладки и сохранённые фильтры** для активов и отчётов, массовые операции (перемещение, назначение, списание, печать наклеек).
- **Дашборд:** KPI, плитки разделов, дерево локаций, «требует внимания», последние события и графики по статусам, типам, стоимости по валютам, топ отделов и тренду гарантий; режимы «Минимальный»/«Подробный».
- **Уведомления в UI:** колокольчик с непрочитанными событиями (гарантии, ремонт, лицензии, backup), настраиваемые пороги и каналы.
- **Интерфейс:** glass glow тема, светлая/тёмная/системная, RU/EN с ленивой загрузкой перевода, локализованные даты/числа/валюты, toasts, модальные подтверждения, focus-trap, aria, skip-link, PWA-манифест и адаптив под мобильные, FullHD и 2K.

### Отчёты и обмен данными
- **Отчёты:** «Что у кого», «Что за отделами», «Истекающие гарантии», экспорт XLSX/CSV и печать в PDF через браузер.
- **Импорт CSV:** активы и локации, dry-run предпросмотр, сопоставление локаций по иерархическому пути (`Офис/Серверная`), шаблоны колонок.
- **Интеграция с 1С/ERP:** выгрузка активов `/api/v1/integrations/1c/assets.csv`, импорт из 1С с предпросмотром конфликтов.
- **API:** REST `/api/v1/*`, единый формат `{ data, meta }` / `{ data }` / `{ error: { code, message } }`, API-токены `Authorization: Bearer`.
- **Webhooks/Telegram:** уведомления о списании, перемещении, ремонте и истечении сроков.
- **OIDC/LDAP SSO:** настройка через UI администратора.
- **Плановые отчёты:** ежедневная/еженедельная сводка и дайджест истекающих гарантий/лицензий на email.

### Безопасность и эксплуатация
- **CSRF-защита:** synchronizer token (`X-CSRF-Token`) для session-cookie мутаций с ротацией при смене пароля.
- **Security headers Caddy:** CSP, `X-Content-Type-Options`, `X-Frame-Options`, `Referrer-Policy`, `Permissions-Policy`, `Cross-Origin-Opener-Policy`, HSTS.
- **Политика паролей:** top-1000/top-10k, минимальная длина, история, срок действия (опционально) с блокировкой до смены.
- **Сессии:** список активных сессий/устройств с IP и User-Agent, отзыв одной или всех остальных.
- **Аудит:** `/admin/audit` с фильтрами по пользователю, сущности, событию и дате; журнал API-действий.
- **Backup:** `pg_dump -Fc`, проверка дампа, шифрование AES-256, автоматический restore-drill, ротация, rsync и webhook при сбое.
- **Наблюдаемость:** Prometheus `/metrics`, health-дашборд `/admin/health`, `X-Request-Id` в ответах и JSON-логах, агрегация 5xx в БД и опциональный Sentry (`SENTRY_DSN`).
- **Зависимости:** `cargo audit` и `npm audit` в CI, Dependabot для Cargo/npm/Docker/GitHub Actions, закрепление GitHub Actions по SHA и базовых образов по digest.
- **Эксплуатация:** `install.sh` с resume, `update.sh`, `uninstall.sh`, systemd unit, healthcheck бэкапов, лимиты CPU/памяти и log rotation контейнеров.

## Стек

- **Backend:** Rust (edition 2024), axum, sqlx, PostgreSQL 16, argon2, lettre, reqwest, rust_xlsxwriter
- **Frontend:** SvelteKit (SPA, adapter-static), Svelte 5, Vite, `@zxing/browser`, Playwright E2E
- **Deploy:** Docker Compose, Caddy (internal CA), PostgreSQL, backup-контейнер (Alpine)
- **CI/CD:** GitHub Actions, GHCR (multi-arch), GitHub Pages, Dependabot

## Структура

```text
backend/      Rust API, миграции sqlx-кода, тесты
frontend/     SvelteKit SPA, Playwright E2E
migrations/   SQL-миграции
deploy/       docker-compose.yml, Caddyfile, install/update/uninstall/backup
scripts/      bump-version.ps1
docs/         лендинг и документация (GitHub Pages)
```

## Быстрый старт

### Установка на сервер

Требования: Debian/Ubuntu с root/sudo, Docker, не менее 2 ГБ RAM, открытые 80/443 (или свой TLS-режим).

```bash
curl -fsSL https://raw.githubusercontent.com/asmadeusx/tapiora/main/deploy/install.sh \
  | sudo bash -s -- --yes --base-url=https://tapiora.office --version=v1.2.1
```

Установщик поддерживает resume через `/opt/tapiora/.install-state.json`, генерирует секреты и `BACKUP_ENCRYPTION_KEY`, поднимает контейнеры, включает systemd unit и проверяет healthcheck.

После установки откройте сайт и пройдите мастер первичной настройки (`/setup`).

### Обновление и удаление

```bash
sudo /opt/tapiora/update.sh --yes --version=v1.2.1
sudo /opt/tapiora/uninstall.sh --yes          # данные сохраняются
sudo /opt/tapiora/uninstall.sh --yes --purge  # удалить /opt/tapiora полностью
```

## Локальная разработка

### Backend

```bash
# PostgreSQL 16 должен быть запущен
export DATABASE_URL=postgres://tapiora:tapiora@localhost:5432/tapiora
cd backend
cargo run
```

Проверка:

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
npm run dev      # http://localhost:5173 (проксирует /api на localhost:8080)
npm run check
npm run test
npm run build
npm run e2e      # Playwright E2E: нужен запущенный backend + preview
```

Для E2E один раз установите браузер: `npx playwright install chromium`.

### Проверки качества

```bash
cd backend && cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test --all-targets && cargo audit
cd frontend && npm run check && npm run test && npm run build && npm run e2e
```

## Конфигурация

Основные параметры `.env` (подробнее — в [docs/deployment.md](docs/deployment.md)):

| Переменная | Назначение |
| --- | --- |
| `VERSION` | Тег релиза backend-образа |
| `POSTGRES_PASSWORD` | Пароль PostgreSQL |
| `PUBLIC_BASE_URL` | Внешний URL приложения (для QR, cookie, SSO) |
| `SITE_ADDR`, `DEFAULT_SNI` | Адрес сайта и SNI для Caddy |
| `BACKUP_CRON`, `BACKUP_KEEP`, `BACKUP_REMOTE` | Расписание, глубина хранения и rsync backup |
| `BACKUP_ENCRYPTION_KEY` | Ключ шифрования дампов (генерируется install/update) |
| `BACKUP_ALERT_WEBHOOK`, `BACKUP_DRILL` | Уведомление о сбое и restore-drill |
| `BACKUP_STALE_HOURS` | Порог устаревания backup для health |
| `SENTRY_DSN` | Опциональная отправка 5xx-ошибок в Sentry |
| `RUST_LOG`, `LOG_FORMAT` | Уровень и формат логов backend |

## Документация

- [Архитектура](docs/architecture.md)
- [Развёртывание, backup и восстановление](docs/deployment.md)
- [QR-наклейки](docs/qr-labels.md)
- [Прототип](Tapiora_Prototype.md)
- [Лендинг](https://asmadeusx.github.io/tapiora/)
- [English README](README_EN.md)

## Лицензия

MIT — см. [LICENSE](LICENSE).

## Атрибуция иконок

- Иконка «технологии мозга» — автор **Evergrowth**, часть набора *With icons Chrome Иконки*, лицензия **MIT License**. Источник: <https://icon-icons.com/ru/icon/brain-technology/563914>. Файлы: `frontend/static/favicon.svg`, `frontend/static/icons/tapiora-512.png`, `docs/favicon.png`.
