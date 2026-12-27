# Changelog

Все значимые изменения проекта Tapiora документируются в этом файле.
Формат основан на [Keep a Changelog](https://keepachangelog.com/ru/1.1.0/), версионирование — [SemVer](https://semver.org/lang/ru/).

## [Unreleased]

## [v0.7.0] - 2026-12-27

### Added

- Отчёты `/api/v1/reports/what-who`, `/what-departments`, `/warranty` (30/60/90 дней) с фильтрами и поиском.
- Экспорт отчётов в XLSX с учётом текущих фильтров (`/api/v1/reports/export.xlsx`).
- CSV-импорт активов и локаций: dry-run, построчный отчёт (успех/ошибка), автоматическая генерация `short_code` и инвентарных номеров при импорте.
- Страница «Отчёты и импорт»: вкладки отчётов, фильтры, экспорт XLSX, загрузка CSV и таблица результатов.

## [v0.6.0] - 2026-12-27

### Added

- Сценарии жизненного цикла актива: выдача сотруднику (авто-подстановка РМ), закрепление за отделом, возврат, в ремонт (перемещение в локацию «Ремонт»), из ремонта, перемещение, списание.
- История актива: `events` + `assignments`, эндпоинт `/api/v1/assets/{id}/history`, таймлайн событий и таблица назначений в карточке.
- `written_off` — терминальное состояние: действия и редактирование запрещены (`ASSET_WRITTEN_OFF`).
- Модальные окна действий в карточке актива, выбор ответственного/отдела/локации, причина.

### Changed

- Адаптивная вёрстка под FullHD/2K: увеличена рабочая область, таблицы прокручиваются горизонтально внутри карточки, кнопки действий в строках не переносятся, компактные фильтры активов.

## [v0.5.0] - 2026-12-27

### Added

- API активов: CRUD (без hard delete), карточка, `short_code` (`A-000001`) и поиск по коду `/api/v1/assets/by-code/{code}`.
- Автогенерация инвентарных номеров (`<код ООО><номер>` / `<номер>`, длина ≥ 6, глобальный sequence) и ручной ввод с проверкой уникальности.
- Фильтры активов: тип, статус, локация рекурсивно по дереву, сотрудник, отдел, истекающая гарантия (30/60/90), поиск; сортировка и пагинация 25/50/100.
- Привязка ответственного: сотрудник или отдел (взаимоисключающе), даты, стоимость, валюта, заметки, `attrs`.
- Страницы «Активы», карточка актива `/assets/{id}` и публичный роут `/a/{short_code}` с редиректом на логин и возвратом.
- Выбор локации через дерево, RU/EN, glass glow UI, readonly-режим.

## [v0.4.0] - 2026-12-27

### Added

- Дерево локаций `/api/v1/locations/tree` (все типы, вложенные `children`) и CRUD локаций.
- Перемещение локаций (`PATCH /api/v1/locations/{id}` и `POST /api/v1/locations/{id}/move`) с запретом циклов.
- Правило multi-org: вторая корневая организация невозможна без holding (`MULTI_ORG_REQUIRES_HOLDING`).
- Мягкая деактивация локаций: запрет при наличии дочерних узлов или активов с перечислением в ошибке (`LOCATION_HAS_CHILDREN`/`LOCATION_HAS_ASSETS`).
- Фильтр `is_active` для списка локаций; выбор отделов сотрудника только среди активных.
- Страница «Локации»: дерево, создание, редактирование, перемещение и деактивация в glass glow стиле (RU/EN).

## [v0.3.0] - 2026-12-27

### Added

- Сотрудники: API `/api/v1/employees` — список, карточка, создание, изменение и мягкая деактивация (без hard delete).
- Привязка сотрудника к отделу (`locations.type=department`) с валидацией.
- Список сотрудников с поиском, пагинацией 25/50/100 и сортировкой asc/desc по колонкам.
- Минимальный эндпоинт `/api/v1/locations?type=department` для выбора отдела.
- Страница «Сотрудники» в SvelteKit в едином glass glow стиле (RU/EN).

### Fixed

- Исправлена кодировка русских строк в интерфейсе (язык профиля, тире и галочки).

## [v0.2.0] - 2026-12-27

### Added

- Аутентификация: сессии в БД, cookie `HttpOnly`/`SameSite=Lax`, argon2, роли `admin`/`readonly`.
- Политика паролей: минимум 4 символа, проверка top-1000 популярных паролей, смена и сброс пароля.
- Rate limit логина: 5 попыток за 15 минут с блокировкой на 15 минут (in-memory).
- First-Time Launch Wizard: `/api/setup/status`, `/api/setup/init`, шаги 1–7, демо-данные «Рога и Копыта».
- Email-очередь `email_outbox` и SMTP-воркер в backend; HTML-письмо сброса пароля.
- Профиль: email, ФИО, тема (`light`/`dark`/`system`), язык (`ru`/`en`), смена пароля.
- Управление пользователями для администратора: создание, деактивация, временный пароль.
- Миграции №2 и №3: сессии, сбросы паролей, email-очередь и доменная схема (локации, сотрудники, активы, назначения, события).
- SvelteKit UI: вход, мастер настройки, профиль, сброс пароля, пользователи; тёмная тема и RU/EN.

## [v0.1.0] - 2026-12-26

### Added

- Каркас репозитория: backend (Rust/axum/sqlx), frontend (SvelteKit), deploy, docs, CI/CD.
- Эндпоинты `/healthz`, `/readyz`, `/api/setup/status`.
- Миграция №1: таблицы `users`, `settings`.
- `docker-compose.yml` (backend, postgres, caddy, backup), `Caddyfile` (internal CA), `install.sh` (шаги 0–4 + resume), `backup.sh`.
- SvelteKit SPA с заглушками `/` и `/setup`.
- GitHub Actions: CI, release (multi-arch backend image + frontend bundle), GitHub Pages.
- `scripts/bump-version.ps1`, лендинг-заглушка, README, SECURITY, CHANGELOG.

[v0.7.0]: https://github.com/asmadeusx/tapiora/compare/v0.6.0...v0.7.0
[v0.6.0]: https://github.com/asmadeusx/tapiora/compare/v0.5.0...v0.6.0
[v0.5.0]: https://github.com/asmadeusx/tapiora/compare/v0.4.0...v0.5.0
[v0.4.0]: https://github.com/asmadeusx/tapiora/compare/v0.3.0...v0.4.0
[v0.3.0]: https://github.com/asmadeusx/tapiora/compare/v0.2.0...v0.3.0
[v0.2.0]: https://github.com/asmadeusx/tapiora/compare/v0.1.0...v0.2.0
[v0.1.0]: https://github.com/asmadeusx/tapiora/releases/tag/v0.1.0
