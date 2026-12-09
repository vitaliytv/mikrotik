# mikrotik — LMT monitor для MikroTik hAP ax²

Інструменти для MikroTik hAP ax² з одним WAN-каналом: LMT (`ether3`). Другий
канал (BITE, `ether1`), dual-WAN failover і CAKE видалено 2026-12-09: BITE
фізично відсутній, а CAKE не використовується. Увесь моніторинг живе на
роутері (RouterOS scheduler + Netwatch) — жодних python-скриптів чи cron-задач
на Mac.

## Налаштування

Застосунок підключається до RouterOS API (порт 8728). Дані для підключення
беруться з env-змінних або з файлу `~/.mikrotik.env` (поза репозиторієм,
не комітиться):

```
MIKROTIK_HOST=192.168.88.1
MIKROTIK_USER=admin
MIKROTIK_PASS=твій_пароль
```

## Архітектура

- **Маршрутизація** — один DHCP-клієнт на `ether3` (LMT) з default-маршрутом
  через `192.168.0.1` у таблиці `main`. Policy routing, mangle-правил і черг
  (CAKE, simple queue) немає: failover-контролера, резерву й автоматичного
  перемикання теж немає. Трафік іде через стандартну `ethernet-default`,
  fasttrack увімкнений. Сервіси `ftp`, `telnet` і `www` вимкнені, API (`8728`)
  дозволений лише з LAN `192.168.88.0/24`.
- **RouterOS Netwatch** `WAN-quality-lmt-*` — п'ять monitor-only probes кожні
  15 хвилин через канал LMT: ICMP до `1.1.1.1` і `8.8.8.8`, TCP connect до
  `1.1.1.1:443` та DNS resolve `cloudflare.com` через provider resolver
  `192.168.0.1` і через `8.8.8.8`. Probes записують `sent/received`, packet
  loss, `min/avg/max RTT`, jitter, stdev, TCP connect time та DNS
  status/answer у ротацію `wan-quality.*.txt` на диску роутера. Probes
  використовують src-address WAN, окремого routing rule не потрібно. Scheduler `WAN-quality-sync-every-5m` оновлює
  адреси probes після DHCP lease change; source зберігається у
  `scripts/WAN-quality-sync.rsc`, а DNS probes — у `scripts/WAN-quality-dns.rsc`.
- **DNS** — RouterOS роздає себе (`192.168.88.1`) як локальний caching
  resolver, пересилає запити на DNS LMT `192.168.0.1`, тримає cache 4096 KiB,
  чекає відповідь від сервера до 2 s і обмежує повний lookup до 4 s. Налаштування
  зберігається у `scripts/DNS-cache.rsc`.
- **RouterOS interface counters** — script `WAN-quality-interface` і scheduler
  `WAN-quality-interface-every-1h` пасивно записують `tx-queue-drop`,
  `link-downs`, FCS/alignment errors і collisions для `ether3`. Source
  зберігається у `scripts/WAN-quality-interface.rsc`.
- **IPv6:** не налаштований. IPv6 DHCPv6-клієнт LMT видалено 2026-07-15,
  оскільки modem не видавав адресу або delegated prefix.
- **backups/** — історичні санітизовані export-и RouterOS; password/passphrase/
  secret значення замінені на `<redacted>`. Вони відображають конфігурацію
  **до** видалення BITE/CAKE (dual-WAN) і збережені лише як історія.
- **app/** — десктопний Tauri-застосунок (macOS), увесь бекенд на Rust
  (`app/src-tauri/src/routeros.rs` + `lib.rs`), без жодного python:
  - Read-only перегляд фактичного rx/tx-трафіку `ether3` (LMT) кожні 15 с,
    згладженого ковзним середнім за 1 хвилину. Це не тест швидкості й не
    створює трафіку.
  - Панель «Якість» — chunked-читає постійну `wan-quality` історію через
    `/file/read` і показує RTT/jitter/stdev, packet loss, TCP/DNS checks та
    зміни фізичних interface counters для LMT.
  - Панель "Агент" — локальний LLM-агент (omlx) лише з інструментами читання
    стану та логу; він не може змінювати конфігурацію RouterOS.

```
cd app
bun install
bun run tauri dev     # запуск у dev-режимі
bun run tauri build    # зібрати .app / .dmg
```
