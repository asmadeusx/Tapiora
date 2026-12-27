# Tapiora

> IT asset management system with QR labels, hierarchical locations, and mobile-first UI. Rust + PostgreSQL + SvelteKit.

[![CI](https://github.com/asmadeusx/tapiora/actions/workflows/ci.yml/badge.svg)](https://github.com/asmadeusx/tapiora/actions/workflows/ci.yml)
![Version](https://img.shields.io/badge/version-v1.2.0)
![License](https://img.shields.io/badge/license-MIT-green)

**Версия:** v1.2.0 (stable)

## Возможности

- Вход по email, сессии в БД, роли `admin`/`readonly`/`employee` (сотрудник видит свои и отдельские активы), мастер первой настройки, профиль (тема, язык, режим главной), сброс пароля и email-очередь.
- Сотрудники: список с поиском, сортировкой и пагинацией, привязка к отделам, создание/редактирование/деактивация.
- Локации: единое дерево всех типов, создание/редактирование/перемещение, запрет циклов и деактивация с проверкой детей и активов.
- Активы: список с фильтрами (тип, статус, локация рекурсивно, сотрудник, отдел, гарантия, поиск), карточка, генерация инвентарных номеров и `short_code`, роут `/a/{code}`.
- Сценарии актива: выдать, вернуть, в ремонт, из ремонта, списать, переместить, закрепить за отделом; история событий и назначений.
- Отчёты «Что у кого», «Что за отделами», «Истекающие гарантии», экспорт XLSX/CSV/PDF-печать, импорт активов и локаций с dry-run и сопоставлением локаций по пути.
- QR-наклейки: генерация QR на backend, печать на термопринтере (58×40, 70×40) и A4-сетках (3×8, 4×6), встроенный QR-сканер (`@zxing/browser`) с fallback на ручной ввод.
- Мобильный опыт: адаптивная вёрстка, крупные элементы управления, PWA-манифест и иконки.
- Дашборд: KPI, плитки разделов, дерево локаций, «требует внимания», последние события и графики по статусам/типам/стоимости/отделам/гарантиям; режимы «Минимальный»/«Подробный» в профиле.
- Лицензии: реестр ПО, сроки действия, привязка к активам/сотрудникам, уведомления об истечении.
- Инвентаризация: сессии, QR/ручное сканирование, расхождения (найдено/не найдено/перемещено), печатные описи.
- Вложения у активов и локаций (до 10 МБ), печатные формы актов, глобальный поиск `Ctrl+K`, сохранённые фильтры, массовые операции, уведомления в UI, атрибуты `attrs`.
- Интеграции: OIDC/LDAP SSO, API-токены Bearer, вебхуки/Telegram, выгрузка для 1С, плановые email-отчёты, журнал аудита.
- Безопасность и эксплуатация: CSRF-токены, security headers Caddy, настраиваемая политика паролей (top-1000/top-10k, история, срок действия), активные сессии с отзывом, шифрованные backup с restore-drill, `/metrics`, health-дашборд, request-id, Sentry/агрегация ошибок, `cargo audit`/`npm audit`/Dependabot, лимиты ресурсов и log rotation.
- Выбор валюты стоимости, печатная карточка актива, ежедневные email-уведомления о гарантиях и лицензиях администраторам.
- Полный установщик, обновление и удаление: `install.sh`, `update.sh`, `uninstall.sh`, systemd unit, healthcheck бэкапов и документация восстановления.
- Иерархия локаций «группа компаний → юрлицо → офис → кабинет → отдел → рабочее место».
- Учёт активов (ноутбуки, ПК, мониторы, серверы и т.д.), сотрудники, отделы.
- QR-наклейки и мобильный веб-интерфейс.
- Самодостаточный установщик на Debian/Ubuntu через Docker Compose.
- Резервное копирование PostgreSQL с ротацией и rsync.

## Стек

- **Backend:** Rust (edition 2024), axum, sqlx, PostgreSQL 16
- **Frontend:** SvelteKit (SPA, adapter-static)
- **Deploy:** Docker Compose, Caddy (internal CA), backup-контейнер
- **CI/CD:** GitHub Actions, GHCR, GitHub Pages

## Структура

```text
backend/      Rust API
frontend/     SvelteKit SPA
migrations/   SQL-миграции sqlx
deploy/       docker-compose.yml, Caddyfile, install/update/uninstall/backup
scripts/      bump-version.ps1
docs/         лендинг и документация (GitHub Pages)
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
curl http://localhost:8080/api/setup/status
```

### Frontend

```bash
cd frontend
npm install
npm run dev      # http://localhost:5173
npm run check
npm run build
npm run e2e    # Playwright E2E (нужен запущенный backend + preview)
```

## Установка

Полный установщик с resume через `/opt/tapiora/.install-state.json`:

```bash
curl -fsSL https://raw.githubusercontent.com/asmadeusx/tapiora/main/deploy/install.sh \
  | sudo bash -s -- --yes --base-url=https://tapiora.office --version=v1.2.0
```

Обновление существующей установки: `update.sh --version=v1.2.0`; удаление: `uninstall.sh` (данные сохраняются, `--purge` удаляет каталог).

## Документация

- [Архитектура](docs/architecture.md)
- [Развёртывание](docs/deployment.md)
- [QR-наклейки](docs/qr-labels.md)
- [Прототип](Tapiora_Prototype.md)

## Лицензия

MIT — см. [LICENSE](LICENSE).

## Атрибуция иконок

- Иконка «технологии мозга» — автор **Evergrowth**, часть набора *With icons Chrome Иконки*, лицензия **MIT License**. Источник: <https://icon-icons.com/ru/icon/brain-technology/563914>. Файлы: `frontend/static/favicon.svg`, `frontend/static/icons/tapiora-512.png`, `docs/favicon.png`.
