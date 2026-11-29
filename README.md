# LocalSearchPC

**Поиск чего угодно на вашем компьютере.**
Текст, документы, фото, аудио, видео и другие файлы — по имени, метаданным, содержимому и смыслу.

[![Windows 11](https://img.shields.io/badge/Windows-11%20x64-0078D4?logo=windows11&logoColor=white)](https://github.com/Danya300/localsearchpc/releases)
[![Rust](https://img.shields.io/badge/Rust-1.85%2B-CE422B?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Native Shell](https://img.shields.io/badge/Native%20Shell-0.7.2-6C63FF)](https://nsh.dev/)
[![License: MIT](https://img.shields.io/badge/License-MIT-2EA043)](LICENSE)

LocalSearchPC — локальный поисковик для Windows 11. Он индексирует выбранные папки, понимает
запросы на русском и английском, ищет по смыслу, а не только по точному названию. Всё работает
на компьютере: без облака, аккаунта и телеметрии.

> Проект находится в стадии 1.0.0. Это настольное приложение, а не веб-сервис.

## Возможности

- **Семантический поиск** — EmbeddingGemma 2 (768-мерные векторы) находит документы по описанию:
  «отчёт по практике», «договор аренды», «рецепт хлеба».
- **GPU-ускорение** — llama.cpp Vulkan по умолчанию (`-ngl 99`) на NVIDIA/AMD/Intel;
  при отсутствии Vulkan автоматический откат на CPU. На RTX 5070 эмбеддинги примерно
  в 2.4 раза быстрее, чем на CPU.
- **Гибридный рейтинг** — вектор + полнотекстовый FTS5 + точное имя/путь файла.
- **Русская морфология** — стемминг и синонимы: `кошка ≈ кот ≈ котёнок`, `собака ≈ пёс ≈ щенок`.
- **Фильтры по типу** — `видео`, `фото`, `документы`, `таблицы`, `презентации`, `музыка`,
  `архивы`, `код`, `pdf`, `word`, `excel`.
- **Извлечение текста** — TXT, MD, код, HTML/CSV, PDF с текстовым слоем, DOCX/ODT,
  XLSX/XLS/ODS, PPTX.
- **Медиа и архивы** — индексируются по имени, пути и метаданным.
- **Инкрементальная индексация** — прогресс, отмена, пакетная запись, повторный проход
  обрабатывает только изменённые файлы.
- **Локально и приватно** — модель и индекс не покидают компьютер; llama.cpp слушает только
  `127.0.0.1`.
- **Нативный интерфейс** — Native Shell (Win32/Direct2D), тёмная тема, `Ctrl+K`, клавиатурная
  навигация по результатам.

## Скачать

Готовые сборки — в разделе [Releases](https://github.com/Danya300/localsearchpc/releases):

| Файл | Назначение |
|---|---|
| `LocalSearchPC-Setup-1.0.0.exe` | Установщик для текущего пользователя, ярлыки на рабочем столе и в «Пуск» |
| `LocalSearchPC-1.0.0-windows-x64.zip` | Портативная сборка: распаковать и запустить `LocalSearchPC.exe` |

Требования: Windows 11 x64. Модель и llama.cpp уже включены в сборку (~335 МБ).
Установщик не требует прав администратора. Приложение не подписано, поэтому SmartScreen
может показать предупреждение — «Подробнее» → «Выполнить в любом случае».

## Как пользоваться

1. Установите приложение или распакуйте портативную сборку.
2. Нажмите `+` рядом с «ПАПКИ ПОИСКА» и выберите папку (например, `Документы` или конкретный проект).
3. Дождитесь завершения индексации — прогресс виден в левой панели; индексацию можно остановить.
4. Введите запрос: обычный текст, описание или тип файла (`видео`, `таблицы`, `презентации`).
5. `Ctrl+K` — фокус на поиске, `↑`/`↓` — выбор результата, `Enter` — открыть файл.

> Не добавляйте сразу весь `Downloads` или диск `C:\`: первый проход по десяткам тысяч файлов
> занимает время. Лучше выбирать нужные подпапки — индекс можно пополнять позже.

## Как это работает

```text
TSX UI (Native Shell)
        │  JSON-запросы
        ▼
Rust-модуль localsearchpc-native
        ├── извлечение текста (PDF, DOCX, XLSX, PPTX, текст)
        ├── чанки + стемминг + синонимы
        ├── llama-server (EmbeddingGemma 2, 768d)
        └── libSQL: FTS5 + vector32/vector_distance_cos
```

1. **Сканирование** — обход выбранных папок с исключением `C:\Windows`, `Program Files`,
   `ProgramData`, кэшей AppData, `node_modules`, `.git`, `__pycache__` и временных файлов.
2. **Извлечение** — текст документа режется на чанки; медиа и архивы дают имя/метаданные.
3. **Эмбеддинги** — чанки уходят в локальный `llama-server` пакетами; векторы хранятся в SQLite.
4. **Поиск** — гибридный score: вектор + FTS5 + совпадение имени/пути, с фильтрами по типу.

## Сборка из исходников

Нужны:

- Windows 11 x64;
- [Native Shell](https://nsh.dev/) 0.7.2+ (`nsh` в `PATH`);
- Rust MSVC (stable) и Visual Studio Build Tools с C++ и Windows SDK;
- LLVM (для сборки зависимостей Native Shell);
- NSIS — только для установщика.

```bat
call "C:\Program Files\Microsoft Visual Studio\2022\BuildTools\Common7\Tools\VsDevCmd.bat" -arch=amd64
rustup default stable-x86_64-pc-windows-msvc
nsh check
nsh test
nsh run --target windows
```

Если в `PATH` раньше стоит GNU `rustc`, поставьте MSVC-тулчейн первым:

```bat
set "PATH=%USERPROFILE%\.rustup\toolchains\stable-x86_64-pc-windows-msvc\bin;%PATH%"
```

### Ресурсы модели

В git не хранятся тяжёлые бинарники. Для сборки нужны:

```text
resources/
  llama/
    llama-server.exe
    ggml-vulkan.dll
    *.dll
  models/
    embeddinggemma-2-Q8_0.gguf
    LICENSE-Apache-2.0
    NOTICE-EmbeddingGemma2
```

Модель — EmbeddingGemma 2 GGUF (Q8_0), `llama-server.exe` — Windows x64 **Vulkan**-сборка
llama.cpp. На машине без Vulkan приложение перезапускает модель на CPU. Подробности и
лицензии: [`resources/README.md`](resources/README.md). В готовых релизах эти файлы уже
внутри архива/установщика.

### Пакет и установщик

```bat
nsh package --target windows
robocopy resources .nsh\out\LocalSearchPC\resources /E
tar -a -c -f .nsh\out\LocalSearchPC.zip -C .nsh\out LocalSearchPC
makensis installer.nsi
```

`nsh package` создаёт `.nsh\out\LocalSearchPC\LocalSearchPC.exe` и runtime NSH. Папка
`resources\` копируется рядом с exe. Установщик — `dist\LocalSearchPC-Setup-1.0.0.exe`.

### Самопроверка

```bat
LocalSearchPC.exe --self-test --self-test-out=selftest.json
```

Проверяются запуск модели, индексация текстов и PDF, гибридный поиск и фильтр `видео`.
В релизной сборке 8/8 проверок.

## Данные и приватность

`%APPDATA%\LocalSearchPC`:

- `settings.json` — выбранные папки;
- `index.db` (+ WAL) — каталог, чанки, FTS5, векторы;
- `logs\llama.log`, `logs\app.log` — локальные логи.

При первом запуске данные из старой папки `%APPDATA%\Linza` автоматически копируются.
Очистка индекса не удаляет файлы на диске. Сетевых запросов, кроме локального
`llama-server` на `127.0.0.1`, приложение не делает.

## Производительность

- GPU-инференс через Vulkan (`-ngl 99`), автоматический CPU-fallback.
- Запись в БД — пачками по 32 файла.
- Эмбеддинги — общим батчем до 128 фрагментов сразу для нескольких файлов (меньше HTTP-запросов).
- Сначала обрабатываются небольшие файлы.
- Ограничения на документ: 4 МБ текст, 12 МБ PDF/Office, 120 тыс. символов, 64 чанка.
- Файлы категории «other» (exe/dll/iso и т. п.) пропускаются.

На RTX 5070 Vulkan-эмбеддинги в тесте дали ~0.8 с на 32 текста против ~2.0 с на CPU
(6 потоков). На большой папке скорость зависит от количества документов и мощности GPU/CPU;
полный проход по 185 тыс. файлов всё равно занимает время. Индексация возобновляется с
места остановки. Отключить GPU можно переменной `LOCALSEARCHPC_GPU_LAYERS=0`.

## Ограничения

- Только Windows x64.
- Содержимое изображений, аудио и видео не распознаётся — только имя, путь и метаданные.
- OCR изображений и сканированных PDF не поддерживается; PDF нужен с текстовым слоем.
- Старые `.doc`/`.ppt` (не `.docx`/`.pptx`) не извлекаются.
- Поиск по векторам — точный перебор `vector_distance_cos`; ANN-индекса пока нет.
- Интерфейс на русском; установщик и приложение не подписаны.

## Структура

```text
App.tsx, src/, assets/          UI Native Shell (TSX)
ext/localsearchpc-native/       Rust-бэкенд: БД, извлечение, модель, поиск
resources/                      модель и llama.cpp (бинарники не в git)
nsh.json, nsh.lock              конфигурация Native Shell
installer.nsi                   установщик NSIS
scripts/make_icon.py            генерация иконки и логотипа
demo-docs/                      маленький набор файлов для проверки фильтров
```

## Лицензии

Код проекта — [MIT](LICENSE). Сторонние компоненты и их лицензии перечислены в
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md):

- EmbeddingGemma 2 — Apache-2.0;
- llama.cpp — MIT;
- Native Shell — Apache-2.0;
- libSQL/Turso — MIT; Rust-крейты — по лицензиям авторов.

LocalSearchPC — независимый проект, не связан с Microsoft, Google или авторами Native Shell.
Названия Windows и других продуктов принадлежат их правообладателям.
