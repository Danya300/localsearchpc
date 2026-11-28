# Сторонние компоненты

LocalSearchPC использует и/или распространяет следующие компоненты. Полные тексты лицензий
лежат в репозитории и рядом с бинарниками в релизе.

## EmbeddingGemma 2

- Назначение: модель эмбеддингов (768-мерные векторы).
- Лицензия: **Apache License 2.0**.
- Файлы: `resources/models/embeddinggemma-2-Q8_0.gguf`,
  `resources/models/LICENSE-Apache-2.0`, `resources/models/NOTICE-EmbeddingGemma2`.
- Модель распространяется в составе релизных сборок вместе с уведомлениями.

## llama.cpp

- Назначение: локальный `llama-server.exe`, инференс модели на CPU.
- Лицензия: **MIT**, Copyright (c) 2023-2026 The ggml authors.
- Текст: `resources/llama/LICENSE-llama.cpp`.
- Проект: <https://github.com/ggml-org/llama.cpp>.

## Native Shell (NSH)

- Назначение: нативный runtime и UI-слой приложения.
- Лицензия: **Apache License 2.0**.
- Runtime NSH входит в релизную сборку (`nsh/` рядом с `LocalSearchPC.exe`).
- Проект: <https://nsh.dev/>.

## libSQL / Turso

- Назначение: встроенная база данных, FTS5 и векторные функции.
- Лицензия: **MIT**.
- Проект: <https://github.com/tursodatabase/libsql>.

## Rust-крейты

Бэкенд использует открытые крейты, включая `tokio`, `serde`, `walkdir`, `encoding_rs`,
`rust-stemmers`, `zip`, `quick-xml`, `pdf-extract`, `calamine`, `anyhow`, `ureq`, `open`, `rfd`.
Их лицензии указаны в `Cargo.lock` и метаданных соответствующих пакетов (как правило MIT
или Apache-2.0).

## Иконка и логотип

Иконка `icon.png`, `icon-256.png` и логотип `assets/logo.png` созданы для LocalSearchPC
скриптом `scripts/make_icon.py` и распространяются по лицензии MIT вместе с проектом.

## Товарные знаки

Windows и другие названия продуктов принадлежат их правообладателям. LocalSearchPC —
независимый проект, не связанный с Microsoft, Google, авторами Native Shell, llama.cpp
или libSQL.
