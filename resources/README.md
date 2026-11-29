# Ресурсы модели и llama.cpp

Эти файлы не хранятся в git из-за размера (сотни мегабайт). В готовых релизных сборках
они уже включены. Для сборки из исходников положите их сюда:

```text
resources/
  llama/
    llama-server.exe
    llama.dll
    ggml.dll
    ggml-base.dll
    ggml-cpu.dll
    ... остальные DLL из Windows-сборки llama.cpp
    LICENSE-llama.cpp
    LICENSE-LLVM-OpenMP
  models/
    embeddinggemma-2-Q8_0.gguf
    LICENSE-Apache-2.0
    NOTICE-EmbeddingGemma2
```

## Модель

Нужен GGUF-файл **EmbeddingGemma 2**, квантование **Q8_0**, с именем
`embeddinggemma-2-Q8_0.gguf`. Модель распространяется по Apache-2.0; сохраните рядом
`LICENSE-Apache-2.0` и `NOTICE-EmbeddingGemma2` из этого репозитория.

Приложение ожидает ровно этот путь:

```text
resources/models/embeddinggemma-2-Q8_0.gguf
```

## llama.cpp

Нужна Windows x64 **Vulkan**-сборка llama.cpp с `llama-server.exe` и DLL, включая
`ggml-vulkan.dll`. Положите exe и все DLL в `resources/llama/`. Приложение запускает:

```text
llama-server.exe -m ...\embeddinggemma-2-Q8_0.gguf --embeddings --pooling mean
  -c 2048 -b 2048 -ub 512 -np 1 --host 127.0.0.1 --port <свободный>
  --no-webui --no-mmproj -ngl 99
```

Если `ggml-vulkan.dll` найден, приложение включает GPU (`-ngl 99`); если Vulkan
недоступен, автоматически перезапускает модель на CPU (`-ngl 0`). Принудительно
отключить GPU можно переменной `LOCALSEARCHPC_GPU_LAYERS=0`.

Лицензия llama.cpp — MIT, текст в `resources/llama/LICENSE-llama.cpp`.

## Проверка

После сборки:

```bat
nsh package --target windows
robocopy resources .nsh\out\LocalSearchPC\resources /E
.nsh\out\LocalSearchPC\LocalSearchPC.exe --self-test --self-test-out=selftest.json
```

Ожидается `"ok": true` и 8 успешных проверок.
