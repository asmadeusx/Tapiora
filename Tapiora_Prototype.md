# Tapiora — Прототип (v6)

> IT-система учёта активов с иерархией локаций «от группы компаний до рабочего места», QR-наклейками, мобильной веб-мордой и самодостаточным установщиком.

**Стек:** Rust (axum, sqlx) · PostgreSQL 16 · SvelteKit · Docker Compose · Caddy (internal CA) · GitHub Actions.

---

## Содержание

1. [Название и репозиторий](#1-название-и-репозиторий)
2. [Стек](#2-стек)
3. [Версионирование](#3-версионирование)
4. [Структура репозитория](#4-структура-репозитория)
5. [Доменная модель](#5-доменная-модель)
6. [Функциональные требования](#6-функциональные-требования)
7. [UI/UX — правила](#7-uiux--правила)
8. [Установщик install.sh](#8-установщик-installsh)
9. [First-Time Launch Wizard](#9-first-time-launch-wizard)
10. [API — контракт](#10-api--контракт)
11. [Тесты и качество](#11-тесты-и-качество)
12. [Roadmap — срезы](#12-roadmap--срезы)
13. [Ключевые решения (финал)](#13-ключевые-решения-финал)

---

## 1. Название и репозиторий

| Параметр | Значение |
| --- | --- |
| Название | Tapiora |
| Репозиторий | `github.com/asmadeusx/tapiora` (личный, публичный) |
| Лицензия | MIT |
| Логотип | позже |
| Образы | `ghcr.io/asmadeusx/tapiora-backend` (multi-arch `amd64`/`arm64`) |
| Каталог установки | `/opt/tapiora` |
| Systemd unit | `tapiora.service` |
| Compose project | `tapiora` |
| Домен (пример) | `tapiora.office` (через `PUBLIC_BASE_URL`) |

**Description для GitHub:**

> IT asset management system with QR labels, hierarchical locations, and mobile-first UI. Rust + PostgreSQL + SvelteKit.

---

## 2. Стек

### 2.1. Бэкенд

- Rust (stable, edition 2024)
- `axum` — HTTP
- `sqlx` — PostgreSQL + миграции (`sqlx migrate`)
- `tokio` — рантайм
- `tower` / `tower-http` — middleware
- `tracing` — структурированные логи (JSON в prod, pretty в dev)
- `argon2` — пароли
- `qrcode` — генерация QR
- `lettre` — SMTP-клиент (email-очередь)
- `serde` / `serde_json`
- `uuid` v7 — PK
- `chrono` / `time`
- `validator` или `garde` — валидация DTO

### 2.2. Фронтенд

- SvelteKit (SPA, `adapter-static`)
- Mobile-first CSS
- Тёмная / светлая тема (`light` | `dark` | `system`), CSS-переменные + `data-theme`
- RU / EN, выбор в профиле
- `manifest.json` + `theme-color`
- Позже: `zxing-js` (встроенный сканер — прогрессивное улучшение)

### 2.3. БД

- PostgreSQL 16
- Миграции — SQL-файлы в `migrations/`
- `jsonb` для `attrs` у активов и локаций

### 2.4. Деплой

Docker Compose, 4 контейнера:

| Контейнер | Назначение |
| --- | --- |
| `backend` | Rust (API + воркер email-очереди) |
| `postgres` | PostgreSQL 16 |
| `caddy` | reverse proxy + статика фронта (вариант A) |
| `backup` | `pg_dump` + ротация + `rsync` (сразу «по уму») |

- Наружу — только Caddy (80/443); Postgres и backend — во внутренней сети.
- TLS: Caddy internal CA по умолчанию, `--tls=off` — опция.
- Чистая ОС (Debian/Ubuntu), root/sudo, порты 80/443 свободны.
- Backup: `pg_dump -Fc` по крону (`BACKUP_CRON=0 3 * * *`), ротация `BACKUP_KEEP=14`, опц. `rsync` (`BACKUP_REMOTE`), healthcheck «последний бэкап не старше 26h».

### 2.5. CI/CD

- GitHub Actions → `ghcr.io/asmadeusx/tapiora-backend` (multi-arch `amd64`/`arm64`)
- CI: `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, `svelte-check`, `npm run build`
- Release: по тегу `vX.Y.Z`
- Лендинг: `docs/` → GitHub Pages (`pages.yml`)

---

## 3. Версионирование

- SemVer, теги `vX.Y.Z`.
- `v0.x.y` — pre-release (GitHub Release `prerelease: true`).
- `v1.0.0+` — стабильные + обновление `latest`-тега.
- `docker-compose.yml`: `image: ghcr.io/asmadeusx/tapiora-backend:${VERSION:-v1.0.0}`
- `scripts/bump-version.ps1` — правит версию в `Cargo.toml`, `package.json`, `.env.example`, `docker-compose.yml`, `docs/index.html`, `README.md`, `CHANGELOG.md`. **Не делает** `git commit` / `tag` / `push`.
- `CHANGELOG.md` — ручной, в конце секции — ссылка на список коммитов (`compare/vX.Y.Z...vA.B.C`).
- Публичный API: `/api/v1/...`

---

## 4. Структура репозитория

```text
tapiora/
├── .github/workflows/{ci,release,pages}.yml
├── backend/
│   ├── Cargo.toml
│   ├── Dockerfile              # multi-stage: rust → debian:bookworm-slim
│   └── src/{main.rs, api/, application/, domain/, infra/}
├── frontend/
│   ├── package.json
│   ├── Dockerfile              # multi-stage: node → статика
│   ├── svelte.config.js
│   └── src/
├── migrations/                 # SQL-миграции (sqlx)
├── deploy/
│   ├── docker-compose.yml
│   ├── Caddyfile
│   ├── install.sh
│   ├── update.sh
│   ├── uninstall.sh
│   ├── backup.sh
│   └── .env.example
├── scripts/bump-version.ps1
├── docs/                       # GitHub Pages
│   ├── index.html              # лендинг
│   ├── assets/
│   ├── architecture.md
│   ├── deployment.md
│   └── qr-labels.md
├── .gitignore, .env.example
├── CHANGELOG.md, LICENSE, README.md, SECURITY.md
```

---

## 5. Доменная модель

### 5.1. Локации — единое дерево

```sql
locations
  id          uuid v7 pk
  parent_id   uuid null fk → locations.id
  type        text not null
              -- holding | legal_entity | office | room | department | workplace
              -- | rack | warehouse | common | repair
  name        text not null
  code        text null        -- для legal_entity — код организации; для room/workplace — номер
  attrs       jsonb not null default '{}'
  notes       text null
  is_active   bool not null default true
  created_at, updated_at
```

- **Иерархия:** `holding → legal_entity → office → room → department → workplace` (+ `warehouse`, `rack`, `common`, `repair`). Произвольная глубина, запрет циклов, нельзя удалить узел с детьми/активами (только `is_active=false`).
- **Multi-org:** один `legal_entity` без `holding`; второй — только под `holding`. Ошибка `MULTI_ORG_REQUIRES_HOLDING`.
- **«Ремонт»** — узел типа `repair`; при сценарии «В ремонт» актив перемещается туда, `status=repair`, `employee_id=null`, `department_id=null`.

**Пример иерархии:**

```text
holding «ГК Рога и Копыта»
├── legal_entity «ООО Рога» (code=RG)
│   └── office «Офис на Пушкинской»
│       └── room «Кабинет 1»
│           ├── department «Бухгалтерия»
│           │   ├── workplace «РМ-123»
│           │   └── workplace «РМ-125»
│           └── department «Ревизоры»
│               └── workplace «РМ-321»
└── legal_entity «ООО Копыта» (code=KP)
    └── office «Офис на Колотушкина»
        └── room «Кабинет 2»
            ├── department «Отдел продаж»
            │   ├── workplace «РМ-344»
            │   └── workplace «РМ-555»
            └── department «Отдел закупок»
                └── workplace «РМ-643»
```

### 5.2. Сотрудники

```sql
employees
  id            uuid v7 pk
  full_name     text not null
  position      text null
  department_id uuid null fk → locations.id   (type = department)
  tab_number    text null
  email         text null
  phone         text null
  is_active     bool not null default true
  created_at, updated_at
```

### 5.3. Активы

```sql
assets
  id                uuid v7 pk
  short_code        text unique not null   -- «A-000123» (sequence)
  inventory_number  text unique null       -- «FP000123» (в БД без #), опционально
  serial_number     text null              -- опционально
  name              text not null
  type              text not null
                    -- laptop | pc | monitor | ups | printer | mfp | server | switch
                    -- | phone | tablet | other
  manufacturer      text null
  model             text null
  status            text not null
                    -- in_use | storage | repair | written_off
  location_id       uuid not null fk → locations.id
  employee_id       uuid null fk → employees.id    -- ИЛИ
  department_id     uuid null fk → locations.id    -- ИЛИ (CHECK: не оба)
  attrs             jsonb not null default '{}'
  purchase_date     date null
  warranty_until    date null
  cost              numeric(14,2) null
  cost_currency     text not null default 'RUB'    -- ISO 4217, UI — RUB-only в MVP
  notes             text null
  created_at, updated_at
```

- **Ответственный** = `employee_id` ?? `department_id` ?? `workplace.attrs.employee_id` ?? «не закреплён».
- `transit` — убран из MVP. `written_off` — терминально (с записью в `events`).

### 5.4. Пользователи и роли

```sql
users
  id            uuid v7 pk
  email         text unique not null              -- логин = email
  password_hash text not null
  role          text not null                     -- admin | readonly
  employee_id   uuid null fk → employees.id
  theme         text not null default 'system'    -- light | dark | system
  language      text not null default 'ru'        -- ru | en
  is_active     bool not null default true
  created_at, updated_at
```

- `admin` — полный доступ.
- `readonly` — только просмотр.
- Заложено: `users.employee_id` + `assets.department_id` → роль `employee` (видит своё и своего отдела) — позже.

### 5.5. История, аудит, сброс пароля, email

**assignments**

```sql
assignments
  id
  asset_id
  employee_id    (null)
  department_id  (null)
  location_id    (null)
  assigned_at
  returned_at    (null)
  reason
```

**events**

```sql
events
  id
  entity_type
  entity_id
  event_type
  actor_id       (null)
  payload_jsonb
  created_at
```

**password_resets**

```sql
password_resets
  id
  user_id
  token_hash
  expires_at
  used_at        (null)
  created_at
```

**email_outbox**

```sql
email_outbox
  id
  to_email
  subject
  body_text
  body_html      (null)
  status         -- pending | sent | failed
  attempts
  last_error     (null)
  created_at
  sent_at        (null)
```

### 5.6. Настройки

```sql
settings
  key   text pk
  value jsonb not null
```

**Ключи MVP:**

- `organization_name`
- `inventory_format` — `with_org_code` | `without_org_code`
- `inventory_number_length` — ≥ 6
- `inventory_next_seq`
- `short_code_next_seq`
- `public_base_url`
- `email_enabled`, `email_smtp_host`, `email_smtp_port`, `email_smtp_username`, `email_smtp_password` (не логируется), `email_from_address`, `email_from_name`
- `warranty_notify_days` — `[30, 60, 90]`

### 5.7. Инвентарник и short_code

- **Инвентарник:** `<код ООО><номер>` или `<номер>`, длина ≥ 6, глобальный sequence (один на систему). Код ООО — из `locations.code` у ближайшего `legal_entity`-предка `location_id`. На наклейке — `#FP000123` (в БД без `#`).
- Авто-генерация + ручной ввод с проверкой `unique`.
- Изменение формата после появления активов — предупреждение, но технически возможно (фиксируется в `events`).
- **short_code** — `A-000123`, глобальный sequence, стабильный, для URL `/a/{code}`.

---

## 6. Функциональные требования

### 6.1. MVP

- **Аутентификация:** логин = email, сессии в БД + cookie `HttpOnly` / `SameSite=Lax`, argon2.
- **Пароли:** min 4, рекоменд. 6, проверка top-1000, макс. не ограничена.
- **Сессии:** 7 дней sliding, инвалидация при смене пароля / деактивации.
- **Rate limit login:** 5/15 мин с IP, блок 15 мин (in-memory).
- **Восстановление пароля:** через email (токен TTL 1 час, одноразовый) + админ-панель (временный пароль в UI).
- **Профиль:** email, ФИО, тема (`light`/`dark`/`system`), язык (`ru`/`en`), смена пароля.
- **Сотрудники:** CRUD + список, привязка к отделу.
- **Локации:** дерево (все типы), CRUD, перемещение, запрет циклов, сиды.
- **Активы:** список с фильтрами (тип, статус, локация рекурсивно, сотрудник, отдел, истекающая гарантия, поиск), карточка, CRUD, `short_code`, роут `/a/{code}`, выбор локации через дерево, привязка к сотруднику/отделу, авто/ручной инвентарник, `cost_currency`.
- **Сценарии:** Выдать (автоподстановка РМ сотрудника, можно изменить), Вернуть, В ремонт (локация «Ремонт»), Из ремонта, Списать, Переместить, Закрепить за отделом (отдел предзаполняется).
- **История актива:** `events` + `assignments`.
- **Отчёты:** «Что у кого», «Что за отделами», «Истекающие гарантии» (30/60/90), XLSX-экспорт (с текущими фильтрами), CSV-импорт (dry-run + построчный отчёт; в MVP — активы + локации).
- **Адаптивная вёрстка** — mobile-first CSS.
- `manifest.json` + `theme-color`.

### 6.2. QR и наклейки (Срез 7)

- Генерация QR на бэке (`qrcode`), `GET /api/assets/{id}/qr.png` (не кэшировать `immutable`; `Cache-Control: public, max-age=86400`).
- URL: `<PUBLIC_BASE_URL>/a/{short_code}`
- Сканирование — нативное (камера телефона).
- Макет этикетки:

```text
┌─────────────────────┐
│      ████████       │
│      ██ QR ██       │
│      ████████       │
│   #FP000123         │  ← инвентарник (если есть)
│   HOSTNAME / FP-123 │  ← краткое название (если есть)
└─────────────────────┘
```

- **Печать:** термопринтер (58×40, 70×40) + A4-сетки (3×8, 4×6), конфигурируемо.
- **Права:** авторизация обязательна; не залогинен → логин с `?next=/a/{code}`; `readonly` — read-only, `admin` — с кнопками.
- **При смене домена:** старые наклейки битые → либо алиас DNS, либо перегенерация.

### 6.3. Мобильный опыт (Срез 8)

- Полировка карточки под мобилу (крупные кнопки действий, thumb-зона).
- PWA-иконки.
- Позже: `zxing-js` (прогрессивное улучшение).

---

## 7. UI/UX — правила

- **Даты:** `DD.MM.YYYY`
- **Валюта:** RUB-only в MVP (поле `cost_currency` есть).
- **Пагинация:** 50 по умолчанию (25/50/100).
- **Сортировка:** asc/desc на всех колонках; по умолчанию — `updated_at desc`.
- **Тёмная тема:** `light` | `dark` | `system`, выбор в профиле.
- **Языки:** RU / EN, выбор в профиле.
- **Обязательные поля актива:** `name`, `type`, `status`, `location_id` (остальное опционально).
- **Формат ответа API:** списки — `{ data, meta: { page, per_page, total } }`, единичные — `{ data }`, ошибки — `{ error: { code, message } }`.
- **Healthcheck:** `/healthz` (liveness) + `/readyz` (readiness, БД доступна).
- **Graceful shutdown backend:** SIGTERM → дождаться запросов → exit.
- **Connection pool:** sqlx — `max_connections=10`, `acquire_timeout=5s`.
- **Таймзона:** `timestamptz` в БД, отображение в TZ браузера.
- **CSRF:** `SameSite=Lax` + строгие HTTP-методы (никаких `GET /delete`).
- **Hard delete:** нет нигде; деактивация с активами → ошибка со списком.
- **Логи:** не логировать пароли, cookie, SMTP-пароль.
- **`.env`:** `chmod 600`, не в образ.

---

## 8. Установщик install.sh

- Чистый bash + флаги (`--yes`, `--base-url=...`, `--version=...`, `--tls=internal|off`).
- Идемпотентный, resume через `/opt/tapiora/.install-state.json` (атомарная запись `tmp+mv`).
- Только чистая Debian/Ubuntu, root/sudo, 80/443 свободны.

**Шаги:**

| Шаг | Действие | Проверка |
| --- | --- | --- |
| 0 | Preflight (ОС, arch, диск ≥ 5 ГБ, RAM ≥ 2 ГБ, порты, интернет до ghcr.io/github.com) | read-only |
| 1 | Install Docker (`get.docker.com`) | `docker compose version` |
| 2 | Create dirs (`/opt/tapiora/{data/postgres,data/backups,static}`) | `mkdir -p` |
| 3 | Generate secrets → `.env` (`chmod 600`) | `.env` есть? |
| 4 | Download configs (`docker-compose.yml`, `Caddyfile`) по тегу | хэш/версия |
| 5 | `docker compose pull` | всегда |
| 6 | Start postgres, ждать `pg_isready` | poll |
| 7 | Start backend (миграции на старте), ждать `/healthz` | poll до 60 с |
| 8 | Start caddy, ждать через Caddy | poll |
| 9 | Start backup | — |
| 10 | Systemd unit `tapiora.service` | `systemctl is-enabled` |
| 11 | Summary: URL + «откройте, вас встретит wizard» | — |

**Неинтерактивный режим:**

```bash
curl -fsSL https://raw.githubusercontent.com/asmadeusx/tapiora/main/deploy/install.sh \
  | sudo bash -s -- --yes --base-url=https://tapiora.office --version=v1.0.0
```

---

## 9. First-Time Launch Wizard

- `GET /api/setup/status` → `{ "needs_setup": true|false }`
- `POST /api/setup/init` → только если `users` пуст (иначе `409`)
- **Никаких дефолтных паролей**

**Шаги:**

1. Приветствие.
2. Админ: email, пароль, подтверждение, ФИО.
3. Организация: название (для печатных форм).
4. Формат инвентарника: `with_org_code` / `without_org_code`, длина ≥ 6, превью (`#FP000123` / `#000123`), предупреждение о смене после создания активов.
5. Email (опционально): SMTP host/port/username/password, `from_address`, `from_name` — можно пропустить.
6. Демо-данные: да/нет — ГК «Рога и Копыта»:
   - ООО Рога (`code=RG`), ООО Копыта (`code=KP`);
   - офисы, кабинеты, отделы (Бухгалтерия, Ревизоры, Отдел продаж, Отдел закупок), РМ;
   - 3–4 сотрудника;
   - 8–10 активов разных типов/статусов/привязок.
7. Готово → «войдите под созданным аккаунтом».

---

## 10. API — контракт

Префикс: `/api/v1/...`

**Списки:**

```json
{ "data": [ ... ], "meta": { "page": 1, "per_page": 50, "total": 123 } }
```

**Единичные:**

```json
{ "data": { ... } }
```

**Ошибки:**

```json
{ "error": { "code": "ASSET_IN_REPAIR", "message": "..." } }
```

**Эндпоинты:**

| Группа | Эндпоинты |
| --- | --- |
| Healthcheck | `/healthz`, `/readyz` |
| Setup | `/api/setup/status`, `/api/setup/init` |
| Auth | `/api/v1/auth/login`, `/logout`, `/me`, `/password`, `/password/reset-request`, `/password/reset` |
| Assets | `/api/v1/assets`, `/api/v1/assets/{id}`, `/api/v1/assets/{id}/qr.png`, `/api/v1/assets/{id}/history`, `/api/v1/assets/{id}/actions/{assign\|return\|repair\|...}` |
| Locations | `/api/v1/locations`, `/api/v1/locations/tree` |
| Прочее | Employees, users, settings, reports, import/export — аналогично |

**Публичный (без auth):** `/a/{short_code}` — редирект/страница логина с `?next`.

---

## 11. Тесты и качество

- **Unit-тесты:** доменные инварианты, утилиты.
- **Integration-тесты:** `#[sqlx::test]` (поднимает БД на лету).
- **API-тесты:** `axum::TestClient` / `reqwest` против запущенного бинаря.
- **Frontend:** `svelte-check` + `vitest` для утилит; E2E (Playwright) — позже.
- **CI:** прогон всех тестов на push/PR.

---

## 12. Roadmap — срезы

| Срез | Содержание | Результат |
| --- | --- | --- |
| 0 | Каркас: структура репо, `docker-compose.yml`, Dockerfile-ы, `Caddyfile` (internal CA), скелет `install.sh` (0–4 + resume), `main.rs` (`/healthz`, `/readyz`, `/api/setup/status`), пустой SvelteKit + `/setup`, CI, `release.yml`, `pages.yml` + лендинг-заглушка, `bump-version.ps1`, LICENSE MIT, `README.md`, базовый backup-контейнер, миграция №1 (`users`, `settings`) | Разворачивается на ProxMox, «Hello, Tapiora» в браузере, бэкапы идут |
| 1 | Auth + Wizard целиком: сессии, cookie, роли, login (email), wizard (шаги 1–7), тёмная тема, RU/EN, профиль, rate limit login, восстановление пароля через email, `email_outbox` + воркер (в backend) | Вход, админ, демо-данные |
| 2 | Сотрудники: CRUD + список | Управление сотрудниками |
| 3 | Локации: дерево (все типы, включая `repair`), CRUD, перемещение, запрет циклов, сиды | Дерево «ГК → ООО → Офис → Кабинет → Отдел → РМ» |
| 4 | Активы: CRUD, список с фильтрами, карточка, `short_code`, роут `/a/{code}`, выбор локации, привязка к сотруднику/отделу, авто/ручной инвентарник, `cost_currency` | Управление активами |
| 5 | Сценарии: Выдать, Вернуть, В ремонт (локация «Ремонт»), Из ремонта, Списать, Переместить, Закрепить за отделом + история | Полный жизненный цикл |
| 6 | Отчёты: «Что у кого», «Что за отделами», «Истекающие гарантии», XLSX-экспорт, CSV-импорт (dry-run + отчёт) | Отчётность и миграция с 1С |
| 7 | QR и наклейки: генерация, превью, страница печати (термо + A4), массовая печать | Наклейки на активы |
| 8 | Мобильный опыт: полировка карточки, PWA-иконки, (опц.) `zxing-js` | Удобно с телефона |
| 9 | Backup «по уму»: `rsync`, restore-документация, healthcheck | Надёжные бэкапы |
| 10 | Полный `install.sh` (5–11), `update.sh`, `uninstall.sh` | Полный установщик |
| 11+ | Лицензии, инвентаризация, вложения, печатные формы, уведомления, роль `employee`, выбор валюты в UI | Расширение |

---

## 13. Ключевые решения (финал)

| Тема | Решение |
| --- | --- |
| Название | Tapiora |
| Репозиторий | `github.com/asmadeusx/tapiora`, MIT |
| Сборка | backend + postgres + caddy + backup |
| Фронт | SvelteKit (SPA), статика вшита в Caddy |
| TLS | Caddy internal CA по умолчанию, `--tls=off` — опция |
| CSRF | `SameSite=Lax` + строгие HTTP-методы |
| Auth | Сессии в БД + cookie `HttpOnly`, argon2, логин = email |
| Пароли | Min 4, рекоменд. 6, top-1000, макс. не ограничена |
| Сессии | 7 дней sliding, инвалидация при смене пароля/деактивации |
| Rate limit login | 5/15 мин с IP, блок 15 мин (in-memory) |
| Восстановление пароля | Email (токен TTL 1 час) + админ-панель (временный пароль в UI) |
| Email | Очередь `email_outbox` + воркер в backend (вариант A) |
| SMTP-креды | В `settings` (БД), маскируются в логах |
| Роли MVP | `admin` / `readonly` (+ заложено: `users.employee_id`, `assets.department_id`) |
| Hard delete | Нет нигде |
| Деактивация с активами | Блокировать (ошибка) |
| `transit` | Убран из MVP |
| `written_off` | Терминально |
| Отделы | Узлы дерева локаций типа `department` |
| Группы компаний | `holding` → `legal_entity` (с кодом) → … |
| Multi-org | Одна организация без `holding`; вторая — только под `holding` |
| Ремонт | Отдельная локация типа `repair` |
| Инвентарник | `<код ООО><номер>` или `<номер>`, длина ≥ 6, глобальный sequence |
| Генерация инвентарника | Авто + ручной ввод с проверкой `unique` |
| `short_code` | `A-000123` (sequence) |
| QR | Генерация на бэке, нативное сканирование |
| Этикетки | Термо (58×40, 70×40) + A4-сетки (3×8, 4×6) |
| Домен | `PUBLIC_BASE_URL`, QR с доменом → смена IP не ломает наклейки |
| Валюта | Поле `cost_currency` сразу, UI — RUB-only в MVP |
| Даты | `DD.MM.YYYY` |
| Тёмная тема | Да, сразу (`light` \| `dark` \| `system`) |
| Языки | RU / EN, выбор в профиле |
| Пагинация | 50 по умолчанию (25/50/100) |
| Сортировка | Asc/Desc на всех колонках |
| Демо-данные | ГК «Рога и Копыта» + 8–10 активов |
| Backup | Сразу «по уму»: `pg_dump` + ротация + `rsync` + restore-docs |
| API | `/api/v1/...`, `{ data, meta }`, `{ error: { code, message } }` |
| Тесты | `#[sqlx::test]` + API-тесты |

---

> **Документ — итоговая договорённость по прототипу.** Открытых вопросов нет.
>
> **Следующий шаг — Срез 0:** каркас репозитория, `deploy/`, скелет бэкенда и фронтенда, CI, лендинг-заглушка, базовый backup.