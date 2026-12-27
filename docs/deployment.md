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
├── data/backups/
├── caddy_data/
└── caddy_config/
```

## Резервное копирование

`backup`-контейнер выполняет `backup.sh` по расписанию `BACKUP_CRON` (по умолчанию `0 3 * * *`):

1. `pg_dump -Fc` в `/opt/tapiora/data/backups/tapiora_<UTC timestamp>.dump`;
2. ротация: хранятся последние `BACKUP_KEEP` дампов (по умолчанию 14);
3. опционально `rsync` в `BACKUP_REMOTE` (например `backup@nas:/srv/tapiora/`);
4. запись метки `/opt/tapiora/data/backups/last_success` (UTC).

### Параметры `.env`

| Переменная | По умолчанию | Описание |
| --- | --- | --- |
| `BACKUP_CRON` | `0 3 * * *` | Расписание запуска (UTC) |
| `BACKUP_KEEP` | `14` | Сколько дампов хранить |
| `BACKUP_REMOTE` | пусто | Цель `rsync` (пусто — только локально) |

Для `rsync` по SSH положите приватный ключ и `known_hosts` в `/opt/tapiora/ssh` (каталог монтируется в `/root/.ssh` backup-контейнера только для чтения) и укажите в `.env`:

```dotenv
BACKUP_REMOTE=backup@nas.example:/srv/tapiora/
```

Для локально смонтированного каталога достаточно `BACKUP_REMOTE=/mnt/backup/tapiora/`.

### Healthcheck

Docker проверяет, что:

- существует `/backups/last_success`;
- есть дамп `tapiora_*.dump`, созданный не более 26 часов назад (`-mmin -1560`);
- метка `last_success` обновлялась не более 26 часов назад.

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

2. Восстановите дамп в существующую БД `tapiora` (файл дампа передаётся в контейнер через stdin):

```bash
sudo docker compose exec -T postgres \
  pg_restore -U tapiora -d tapiora --clean --if-exists --no-owner --no-privileges \
  < /opt/tapiora/data/backups/tapiora_20261227_030000.dump
```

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
