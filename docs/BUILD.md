# Сборка Atlas

## macOS: локальная сборка на Apple Silicon

Скрипт `ui/src-tauri/package-macos.sh` собирает приложение из текущего коммита Git (`HEAD`); незакоммиченные изменения не входят в сборку. Модели в приложение не включаются. CLI `atlas-agent` собирается вместе с приложением и помещается в его ресурсы. При запуске Atlas создаёт копию в `~/.local/share/atlas-agent` и ссылку `~/.local/bin/atlas-agent`, не заменяя чужую команду. Если `~/.local/bin` отсутствует в PATH, запускайте CLI по полному пути или добавьте каталог в PATH терминала. Скрипту требуются macOS на Apple Silicon, Git, CMake, Xcode Command Line Tools, Node.js/npm, Rust/Cargo, локальный Cargo cache и заранее подготовленные зависимости:

- каталог runtime llama с `llama-server`, его библиотеками и лицензией;
- каталог PDFium с `lib/libpdfium.dylib`, `include/fpdfview.h`, лицензией и подкаталогом `licenses`;
- каталог `ui/node_modules`, совместимый с lock-файлом проекта.
- исходные репозитории FAISS v1.15.1 и LLVM/OpenMP llvmorg-21.1.8, проверенные на указанных ниже коммитах.
- общий каталог сборки whisper.cpp и WhisperKit для голосового ввода.

Например, подготовить исходники можно так:

```sh
git clone --depth 1 --branch v1.15.1 https://github.com/facebookresearch/faiss.git faiss
git clone --depth 1 --branch llvmorg-21.1.8 --filter=blob:none --sparse https://github.com/llvm/llvm-project.git llvm-project
git -C llvm-project sparse-checkout set openmp cmake llvm/cmake
```

Сборка проверяет коммиты FAISS `75c755c5a1fc854756aaf3bd1131213aeb21d8d1` и LLVM `2078da43e25a4623cab2d0d60decddf709aaea28`, проверяет отсутствие изменений отслеживаемых исходников и копирует только файлы под Git. FAISS и OpenMP собираются для macOS 14 и включаются в приложение вместе с лицензиями.

Для whisper.cpp подготовьте исходники и соберите их на зафиксированном коммите:

```sh
git clone https://github.com/ggml-org/whisper.cpp.git /path/to/whisper.cpp
git -C /path/to/whisper.cpp checkout f92e1e4d1056700c39d4e86c1140f0a088fe1ab6
scripts/macos/build-whisper.sh /path/to/whisper.cpp /path/to/whisper-build
mkdir -p /path/to/native-target /path/to/app-target
```

Соберите WhisperKit в тот же каталог на Apple Silicon с Xcode и Python 3.

```sh
git clone https://github.com/argmaxinc/argmax-oss-swift.git /path/to/argmax-oss-swift
git -C /path/to/argmax-oss-swift checkout 65e902c3126d23ee1c0bfe1bbecea5216b108a68
scripts/macos/build-whisperkit.sh /path/to/argmax-oss-swift /path/to/whisper-build/bin
```

Упаковка требует `whisper-cli`, его библиотеки, `atlas-whisperkit` и `WhisperKit-LICENSE.txt`. Сборка Swift извлекает только WhisperKit и ArgmaxCore из указанного коммита и ограничивает загрузчик токенизатора локальными файлами. Приложение использует whisper.cpp для Metal и CPU. Swift-процесс запрашивает CPU и ANE для кодировщика и декодера, CPU для мел-спектрограммы.

Atlas устанавливает проверенные по SHA-256 компоненты вне пакета приложения в `models/whisperkit-v1` каталога данных. Файлы перечислены в `ui/src-tauri/src/whisperkit.tsv`. При замене приложения сохраняйте этот каталог. Core ML управляет своим кешем отдельно и может повторить компиляцию. Старые модели whisper.cpp и кодировщики при обновлении не удаляются.


В «Настройках поиска» откройте «Голосовой ввод», выберите качество и процессор. Настройки применяются к следующей записи, включая быстрый поиск. Для ANE после основной модели загрузите кодировщик выбранного размера (Base 38 МБ, Small 163 МБ, Medium 568 МБ). При первом запуске Core ML может потребоваться дополнительное время. В пакет и Git модели не включаются. Архив и распакованные файлы сверяются с SHA-256 в `ui/src-tauri/src/voice_encoders.rs`. При подготовке новой версии проверьте соответствие архива и GGML-модели каждому размеру.

```sh
ui/src-tauri/package-macos.sh \
  /path/to/atlas /path/to/llama /path/to/pdfium \
  /path/to/node_modules /path/to/Atlas.app /path/to/faiss /path/to/llvm-project \
  /path/to/native-target /path/to/app-target /path/to/whisper-build/bin
```

Каталоги `target` сохраняют кэш Cargo: сначала для backend, затем для приложения. Скрипт выполняет `cargo build --locked --offline`; без предварительно загруженных зависимостей он завершится ошибкой. Он не подготавливает и не проверяет происхождение внешних библиотек и не заменяет уже существующий выходной файл. Модели речи загружаются отдельно и хранятся вне приложения.

Для запуска или тестирования backend напрямую сначала соберите библиотеки в игнорируемую Git папку (она не должна существовать):

```sh
scripts/macos/build-faiss.sh /path/to/faiss /path/to/llvm-project native/atlas-faiss-rust/vendor/lib
DYLD_LIBRARY_PATH="$PWD/native/atlas-faiss-rust/vendor/lib" cargo test --manifest-path native/atlas-faiss-rust/Cargo.toml
```

Для прямого запуска backend укажите тот же `DYLD_LIBRARY_PATH`, чтобы macOS нашла FAISS; в упакованном приложении библиотеки находятся рядом с backend.

Проверка сценария сборки: `python3 tests/macos/test_build_faiss.py /path/to/faiss /path/to/llvm-project`.

Пакет подписан локальной подписью ad hoc. Это не подпись Apple Developer и не нотариализация: открытие на другом Mac может потребовать дополнительных действий. Сборка на чистом Mac и на Intel Mac не проверена.



## Дополнительная сборка с Apple Neural Engine

Начиная с версии 0.0.47 на Apple Silicon к десяти аргументам `ui/src-tauri/package-macos.sh` можно добавить два абсолютных пути.

11. Каталог с заголовками `llama.h` и `ggml*.h`, `gguf.h` из той же сборки, что и динамические библиотеки в LLAMA_DIR. Проверенная версия llama.cpp — b12001 (eb4e244be).
12. Подготовленный каталог `AtlasANE.mlmodelc` для EmbeddingGemma 2 с семью функциями length32, length320, length416, length672, length800, length1120 и length2048. Это внешний артефакт модели, в Git не входит. Скрипт `native/atlas-ane/build.sh` сверяет контрольные суммы с проверенным пакетом. При смене графа повторно проверьте качество, размещение операций и совместимость индекса до обновления контрольных сумм и версии идентификатора.

Без этих аргументов обычная сборка со стандартным llama.cpp сохраняет CPU и Metal. Для ANE нужны macOS 15+, исходный GGUF BF16 из штатного загрузчика и Swift-процесс рядом с llama-server. На устройстве Python не нужен. Rust запускает процесс с приватной парой сокетов, передаёт текст с префиксом и получает 512 чисел Float32. На CPU остаются токенизация, чтение таблицы и нормализация. Core ML использует CPU и Neural Engine без GPU. Этот режим предназначен только для текста.

При первом обращении к длине Core ML может готовить граф десятки секунд. Короткий запрос прогревается в фоне. Для ANE используется отдельный идентификатор индекса. После смены устройства дождитесь завершения индексации. Если ANE недоступен, выберите CPU или Metal в настройках поиска.

В пакете для конвейерной индексации length320 и length416 используют усреднение с маской. Для короткого length32 остаётся повтор через length320 при некорректной норме. Входы и выходная проекция EmbeddingGemma, размерность, разбиение и нормализация сохранены. Существующий идентификатор ANE остаётся совместимым. При обновлении приложения менять модель, нативный модуль и backend вместе. На обычном локальном индексе Rust отправляет до четырёх фрагментов за запрос. Swift готовит следующий вход параллельно с текущим предсказанием и сохраняет порядок. До пяти функций загружаются по мере необходимости и освобождаются при выгрузке модели.

## Проверка обновления на macOS

Версия 0.0.49 открывает обычные локальные пространства. Для проверки используйте два исполняемых файла сервера и временный каталог внутри проекта. Второй аргумент можно опустить для проверки чистой установки.

```sh
python3 native/atlas-native-http/tests/e2e/local_workspace_transition.py \
  "$NEW_APP/Contents/Resources/resources/atlas-backend" \
  "$OLD_APP/Contents/Resources/resources/atlas-backend"
```

Сценарий сам создаёт базы и тестовые данные. Проверяются дубликат, экспорт, импорт, повторный запуск, сохранность PDF и отказ от записи при обнаружении старых форматов. Для тестов CLI с Unix-сокетами учитывайте ограничение длины пути macOS. Используйте сборки с `test-hook` и одноразовый каталог сокета. Не подключайте тесты к работающему приложению владельца.

## ANE в 0.0.50

Для сборки с ANE нужны оба последних аргумента package-macos.sh. Комплект AtlasANE.mlmodelc проверяется по native/atlas-ane/model.sha256. Подготовьте кеш Cargo, включая sha2-asm 0.6.4, до офлайн-сборки. При смене ABI llama проверьте список зависимостей воркера в native/atlas-llama-rust/src/ane/assets.rs и фактические зависимости otool -L.

В models/ane каталога данных отдельно публикуются model-… с четырьмя файлами Core ML и worker-… с atlas-ane и его библиотеками. Идентификаторы зависят от имён и SHA-256 содержимого. Проверка при запуске сверяет модель со встроенным манифестом и воркер с текущей поставкой. Сборка идёт в закрытом временном каталоге с атомарным переименованием без перезаписи. Повреждённые или неподходящие копии не запускаются и не удаляются автоматически. Для отката сохраните прежнюю сборку. Не переносите в Git кеш или файлы моделей.

Для pilot, source_contract и semantic_rename_real задайте ATLAS_TEST_LLAMA (путь к llama-server) и ATLAS_TEST_EMBEDDER (путь к EmbeddingGemma GGUF). Используйте отдельный короткий TMPDIR из-за длины Unix-сокетов.

```sh
cargo test --locked --offline --release --manifest-path native/atlas-joined-probe/Cargo.toml --test pilot --test source_contract --test semantic_rename_real -- --test-threads=1
```

При проверке обновления запускайте обе версии с одним изолированным каталогом моделей и тестовой базой. Проверьте прежний результат поиска, процесс из worker-…, сохранение inode и времени изменения файлов при неизменной поставке и возврат к ресурсам приложения при появлении постороннего файла в копии воркера.
