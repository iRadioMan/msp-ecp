# МСП-Экспорт

Настольное кроссплатформенное приложение (Tauri 2 + Rust + React) для подготовки и выгрузки сведений о мерах социальной защиты в ГИС ЕЦП, модуль «Размещение сведений о МСЗ(П)».

## Структура

```
core/                # чистый Rust: домен, CSV, импорт, синхронизация, БД, сервисы + тесты
  migrations/        # 001_init.sql
  schema/            # decisions_header.txt (107), facts_header.txt (56)
  src/domain/        # ids, models, checks, csv_spec, validation
  src/csv/           # writer, reader, decisions, facts
  src/import/        # excel, protocol, decisions_template, citizens
  src/sync/          # package (age+gzip), merge
  src/service/       # dictionaries, citizens, decisions, facts, exports, protocol, sync_api, settings_api
  tests/             # интеграционные тесты + fixtures
src-tauri/           # Tauri-приложение: commands.rs, state.rs, lib.rs, tauri.conf.json
src/                 # React + Ant Design фронтенд
docs/operator-guide.md
```

## Проверка

```powershell
cd D:\Dev\msp-ecp
npm ci
npm run typecheck
npm run build
cargo test -p msp-core      # 13 unit + 7 integration
cargo check -p msp-ecp      # компиляция Tauri-приложения
npm run tauri build         # установщик; patch-версия увеличивается автоматически
npm run version:bump        # только поднять версию без сборки
```

Версия хранится в `package.json`, `src-tauri/tauri.conf.json` и `Cargo.toml` (workspace) одновременно; при `tauri build` скрипт `scripts/tauri.mjs` сначала увеличивает patch, затем запускает настоящий CLI. `tauri dev` версию не трогает. Версия выводится в заголовке окна, в шапке и в «Настройках».
```

## Решения по реализации

- Логика вынесена в чистый крейт `msp-core` без зависимости от Tauri — это позволяет быстро и детерминированно тестировать домен/CSV/импорт/синхронизацию (`cargo test -p msp-core`) и держать `src-tauri` тонким слоем команд.
- Типы TypeScript описаны вручную в `src/api/types.ts` (camelCase), совпадают с DTO `serde(rename_all="camelCase")`.
- Детерминированные идентификаторы: гражданин — UUIDv5(NS_CITIZEN, СНИЛС), решение — UUIDv5(NS_DECISION, ОНМСЗ|номер|тип действия), внешний ИД меры — UUIDv5(NS_MEASURE_EXT, ID решения) только для типа 3.
- CSV по умолчанию: UTF-8 BOM, CRLF, разделитель `,`, даты `dd.MM.yyyy`, boolean `true`/`false` (строгий вариант по алгоритму СФР). Вариант шаблона (`;`) переключается настройкой без изменения кода.
- Пакеты обмена `.msp-sync` шифруются обязательно (age, парольная фраза) и сжимаются gzip; слияние — по кортежу `(updated_at, rev, origin_node)` с защитой терминальных статусов и непустого `ecp_measure_id`.
