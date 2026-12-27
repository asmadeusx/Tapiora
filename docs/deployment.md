# Развёртывание Tapiora

## Требования

- Чистая Debian/Ubuntu, root/sudo.
- Архитектура `amd64` или `arm64`.
- Диск ≥ 5 ГБ, RAM ≥ 2 ГБ.
- Свободные порты 80/443.
- Доступ в интернет к `ghcr.io` и `github.com`.

## Установка

```bash
curl -fsSL https://raw.githubusercontent.com/asmadeusx/tapiora/main/deploy/install.sh \
  | sudo bash -s -- --yes --base-url=https://tapiora.office --version=v0.2.0
```

Флаги:

| Флаг | Описание |
| --- | --- |
| `--yes`, `-y` | Неинтерактивный режим |
| `--base-url=<url>` | Публичный URL (`PUBLIC_BASE_URL`) |
| `--version=<tag>` | Тег релиза (например `v0.2.0`) |
| `--tls=internal\|off` | TLS: internal CA Caddy (по умолчанию) или без TLS |

## Шаги установки

| Шаг | Действие | Статус |
| --- | --- | --- |
| 0 | Preflight: ОС, arch, диск, RAM, порты, интернет | Реализовано |
| 1 | Установка Docker (`get.docker.com`) | Реализовано |
| 2 | Каталоги `/opt/tapiora/{data/postgres,data/backups,static,ssh}` | Реализовано |
| 3 | Генерация `POSTGRES_PASSWORD`, `.env` (`chmod 600`) | Реализовано |
| 4 | Загрузка `docker-compose.yml`, `Caddyfile`, `backup.sh`, статики по тегу | Реализовано |
| 5 | `docker compose pull` | Реализовано |
| 6 | Запуск postgres и ожидание `pg_isready` | Реализовано |
| 7 | Запуск backend и ожидание `/healthz` | Реализовано |
| 8 | Запуск caddy и проверка через прокси | Реализовано |
| 9 | Запуск backup | Реализовано |
| 10 | Systemd unit `tapiora.service` | Реализовано |
| 11 | Итоговая сводка с URL | Реализовано |

Идемпотентность и resume обеспечиваются файлом `/opt/tapiora/.install-state.json` (атомарная запись `tmp+mv`).

## Обновление

Обновление до нового релиза (сохраняет `.env` и данные):

```bash
sudo /opt/tapiora/update.sh --version=v0.12.0
```

Или загрузите и запустите скрипт из репозитория:

```bash
curl -fsSL https://raw.githubusercontent.com/asmadeusx/tapiora/main/deploy/update.sh \
  | sudo bash -s -- --version=v0.12.0 --yes
```

`update.sh` обновляет `VERSION` в `.env`, скачивает `docker-compose.yml`, `Caddyfile`, `backup.sh`, статику фронтенда, тянет новый образ backend, пересоздаёт контейнеры и ждёт `/healthz`. Миграции БД применяются при старте backend.

## Удаление

```bash
sudo /opt/tapiora/uninstall.sh --yes
```

По умолчанию сервисы останавливаются, systemd unit удаляется, а `/opt/tapiora` (БД и бэкапы) сохраняется. Для полного удаления с данными:

```bash
sudo /opt/tapiora/uninstall.sh --yes --purge
```

> `--purge` удаляет `/opt/tapiora` вместе с PostgreSQL, бэкапами и `.env` без возможности восстановления.

## Systemd

При установке создаётся и включается юнит `tapiora.service` (`/etc/systemd/system/tapiora.service`), который поднимает compose-проект:

```bash
systemctl status tapiora.service
sudo systemctl start tapiora.service
sudo systemctl stop tapiora.service
```

## Каталог установки

```text
/opt/tapiora/
├── .env                     # chmod 600
├── .install-state.json
├── docker-compose.yml
├── Caddyfile
├── backup.sh
├── ssh/                     # опциональные ключи для rsync по SSH (chmod 700)
├── static/                  # статика фронтенда
├── data/postgres/
├── data/attachments/
├── data/backups/
├── caddy_data/
└── caddy_config/
```

## Резервное копирование

`backup`-контейнер выполняет `backup.sh` по расписанию `BACKUP_CRON` (по умолчанию `0 3 * * *`):

1. `pg_dump -Fc` во временный файл и проверка `pg_restore --list`;
2. шифрование AES-256-CBC (`openssl enc -pbkdf2`) ключом `BACKUP_ENCRYPTION_KEY` в `tapiora_<UTC timestamp>.dump.enc` (при пустом ключе — `.dump`, не рекомендуется);
3. restore-drill (`BACKUP_DRILL=1`): дамп (с расшифровкой при необходимости) восстанавливается во временную БД `tapiora_restore_check_*`, проверяется наличие таблиц, БД удаляется, пишется метка `last_restore_drill`;
4. ротация: хранятся последние `BACKUP_KEEP` дампов (по умолчанию 14);
5. опционально `rsync` в `BACKUP_REMOTE` (например `backup@nas:/srv/tapiora/`);
6. запись метки `/opt/tapiora/data/backups/last_success` (UTC); при ошибке пишется `last_backup_error` и отправляется POST в `BACKUP_ALERT_WEBHOOK`.

`install.sh` и `update.sh` автоматически генерируют `BACKUP_ENCRYPTION_KEY` в `.env` при первом запуске/обновлении. Храните ключ отдельно от копий дампов.

### Параметры `.env`

| Переменная | По умолчанию | Описание |
| --- | --- | --- |
| `BACKUP_CRON` | `0 3 * * *` | Расписание запуска (UTC) |
| `BACKUP_KEEP` | `14` | Сколько дампов хранить |
| `BACKUP_REMOTE` | пусто | Цель `rsync` (пусто — только локально) |
| `BACKUP_ENCRYPTION_KEY` | генерируется | Пароль шифрования дампов (AES-256, `openssl`) |
| `BACKUP_ALERT_WEBHOOK` | пусто | Webhook для уведомления о сбое backup (JSON POST) |
| `BACKUP_DRILL` | `1` | Автоматический restore-drill после каждого backup |
| `BACKUP_STALE_HOURS` | `26` | Порог устаревания backup для health-панели и `/metrics` |
| `SENTRY_DSN` | пусто | Опциональная отправка 5xx-ошибок в Sentry store API |

Для `rsync` по SSH положите приватный ключ и `known_hosts` в `/opt/tapiora/ssh` (каталог монтируется в `/root/.ssh` backup-контейнера только для чтения) и укажите в `.env`:

```dotenv
BACKUP_REMOTE=backup@nas.example:/srv/tapiora/
```

Для локально смонтированного каталога достаточно `BACKUP_REMOTE=/mnt/backup/tapiora/`.

### Healthcheck

Docker проверяет, что:

- существует `/backups/last_success`;
- есть дамп `tapiora_*.dump*` (включая `.dump.enc`), созданный не более 26 часов назад (`-mmin -1560`);
- метка `last_success` обновлялась не более 26 часов назад;
- метка `last_restore_drill` обновлялась не более 7 дней назад.

Интервал проверки — 30 минут. Посмотреть статус:

```bash
cd /opt/tapiora
sudo docker compose ps
sudo docker inspect --format '{{json .State.Health}}' tapiora-backup-1 | jq
```

Ручной запуск бэкапа вне расписания:

```bash
cd /opt/tapiora
sudo docker compose run --rm --entrypoint /bin/sh backup /usr/local/bin/backup.sh
```

Проверить список дампов:

```bash
ls -lh /opt/tapiora/data/backups
```

## Восстановление из дампа

> Восстановление перезаписывает текущие данные. Предварительно снимите свежий дамп.

1. Остановите backend и caddy, чтобы никто не писал в БД:

```bash
cd /opt/tapiora
sudo docker compose stop backend caddy
```

2. Восстановите дамп в существующую БД `tapiora`. Для зашифрованного `.dump.enc` расшифруйте его ключом из `.env` (файл передаётся через stdin):

```bash
cd /opt/tapiora
KEY="$(sudo sed -n 's/^BACKUP_ENCRYPTION_KEY=//p' .env | head -1)"
sudo docker compose run --rm --no-deps -T -e BACKUP_ENCRYPTION_KEY="$KEY" --entrypoint sh backup -c \
  'openssl enc -d -aes-256-cbc -pbkdf2 -pass env:BACKUP_ENCRYPTION_KEY' \
  < data/backups/tapiora_20261227_030000.dump.enc \
  | sudo docker compose exec -T postgres \
      pg_restore -U tapiora -d tapiora --clean --if-exists --no-owner --no-privileges
```

Для незашифрованного `.dump`:

```bash
sudo docker compose exec -T postgres \
  pg_restore -U tapiora -d tapiora --clean --if-exists --no-owner --no-privileges \
  < /opt/tapiora/data/backups/tapiora_20261227_030000.dump
```

> Автоматический restore-drill при каждом backup уже проверяет восстановление в временную БД.

3. Проверьте данные и запустите сервисы:

```bash
sudo docker compose exec -T postgres psql -U tapiora -d tapiora -c "SELECT count(*) AS users FROM users; SELECT count(*) AS assets FROM assets;"
sudo docker compose start caddy backend
sudo docker compose ps
curl -sk https://localhost/readyz
```

Если нужно проверить дамп безопасно, не затрагивая рабочую БД, создайте временную БД:

```bash
sudo docker compose exec -T postgres createdb -U tapiora tapiora_restore_test
sudo docker compose exec -T postgres \
  pg_restore -U tapiora -d tapiora_restore_test --no-owner --no-privileges \
  < /opt/tapiora/data/backups/tapiora_20261227_030000.dump
sudo docker compose exec -T postgres psql -U tapiora -d tapiora_restore_test -c "SELECT count(*) FROM assets;"
sudo docker compose exec -T postgres dropdb -U tapiora tapiora_restore_test
```

После восстановления проверьте вход в веб-интерфейс и логи `tapiora-backend-1`.

## Безопасность и наблюдаемость

- Caddy добавляет security headers: CSP, `X-Content-Type-Options`, `X-Frame-Options`, `Referrer-Policy`, `Permissions-Policy`, `Cross-Origin-Opener-Policy`, HSTS.
- Мутации с session-cookie требуют заголовок `X-CSRF-Token` (synchronizer token сессии); SPA получает его в ответе login/`/api/v1/auth/me`. API-токены `Authorization: Bearer` не требуют CSRF.
- Политика паролей настраивается в `/admin/settings`: top-1000/top-10k, минимальная длина, история, срок действия.
- Активные сессии пользователя отображаются и отзываются в `/profile`.
- `/admin/health` — health-дашборд (БД, backup, restore-drill, 5xx-ошибки, Sentry status). `/metrics` — Prometheus-метрики; `/api/v1/system/health` — JSON для дашборда. Request-id возвращается в `X-Request-Id` и пишется в JSON-логи.
- В CI выполняются `cargo audit` и `npm audit`; Dependabot отслеживает Cargo/npm/Docker/GitHub Actions.
