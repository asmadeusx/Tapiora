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
  | sudo bash -s -- --yes --base-url=https://tapiora.office --version=v0.1.0
```

Флаги:

| Флаг | Описание |
| --- | --- |
| `--yes`, `-y` | Неинтерактивный режим |
| `--base-url=<url>` | Публичный URL (`PUBLIC_BASE_URL`) |
| `--version=<tag>` | Тег релиза (например `v0.1.0`) |
| `--tls=internal\|off` | TLS: internal CA Caddy (по умолчанию) или без TLS |

## Шаги установки

| Шаг | Действие | Статус |
| --- | --- | --- |
| 0 | Preflight: ОС, arch, диск, RAM, порты, интернет | Реализовано |
| 1 | Установка Docker (`get.docker.com`) | Реализовано |
| 2 | Каталоги `/opt/tapiora/{data/postgres,data/backups,static}` | Реализовано |
| 3 | Генерация `POSTGRES_PASSWORD`, `.env` (`chmod 600`) | Реализовано |
| 4 | Загрузка `docker-compose.yml`, `Caddyfile`, `backup.sh`, статики по тегу | Реализовано |
| 5 | `docker compose pull` | Срез 10 |
| 6 | Запуск postgres и ожидание `pg_isready` | Срез 10 |
| 7 | Запуск backend и ожидание `/healthz` | Срез 10 |
| 8 | Запуск caddy и проверка через прокси | Срез 10 |
| 9 | Запуск backup | Срез 10 |
| 10 | Systemd unit `tapiora.service` | Срез 10 |
| 11 | Итоговая сводка с URL | Срез 10 |

Идемпотентность и resume обеспечиваются файлом `/opt/tapiora/.install-state.json` (атомарная запись `tmp+mv`).

## Каталог установки

```text
/opt/tapiora/
├── .env                     # chmod 600
├── .install-state.json
├── docker-compose.yml
├── Caddyfile
├── backup.sh
├── static/                  # статика фронтенда
├── data/postgres/
├── data/backups/
├── caddy_data/
└── caddy_config/
```

## Резервное копирование

`backup`-контейнер выполняет `backup.sh` по расписанию `BACKUP_CRON` (по умолчанию `0 3 * * *`):
`pg_dump -Fc` → ротация до `BACKUP_KEEP` (по умолчанию 14) → опциональный `rsync` в `BACKUP_REMOTE`.
Метка последнего успешного бэкапа — `/opt/tapiora/data/backups/last_success`.
Healthcheck контейнера проверяет свежесть бэкапа (не старше 26 часов).

Восстановление (документация будет расширена в Срезе 9):

```bash
docker compose exec -T postgres pg_restore -U tapiora -d tapiora --clean --if-exists < backup.dump
```
