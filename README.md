# VOID

Кроссплатформенное окно управления Zapret и локальным Cloudflare DoH. Интерфейс React работает в окне Tauri 420 × 550 и доступен в режиме предпросмотра в браузере.

## Quick start / Быстрый старт

VOID is a bilingual Windows/Linux desktop UI for Zapret and a local Cloudflare DoH resolver. The default profile includes YouTube and Discord.

From a fresh clone, run `pwsh -File scripts/vendor.ps1` to fetch and verify the pinned upstream components, then use the commands below.

Из свежего клона сначала выполните `pwsh -File scripts/vendor.ps1`, чтобы скачать и проверить компоненты закреплённых версий. Затем выполните команды ниже.

```powershell
pnpm install --frozen-lockfile
pnpm dev
```

[Vite](http://127.0.0.1:1420) открывает демонстрацию интерфейса. В нативном режиме переключатели вызывают Rust и показывают состояние бэкенда.

```powershell
pnpm tauri dev
pnpm tauri build --bundles nsis
```

Исполняемый файл для Windows находится в src-tauri/target/release/VOID.exe, установщик NSIS — в src-tauri/target/release/bundle/nsis. VOID запрашивает повышение прав через UAC при открытии на Windows.

Для Windows требуются Rust с MSVC, Visual Studio Build Tools с C++ и Windows SDK, а также WebView2. Для Linux требуются зависимости Tauri, в том числе WebKitGTK 4.1 и libappindicator, и nftables для Zapret. Сборку Linux запускают на Linux командой `pnpm tauri build --bundles deb,appimage`. Шаги установки среды описаны в [документации Tauri](https://v2.tauri.app/start/prerequisites/).

## Структура

```text
src/
  main.tsx                    Окно, настройки, команды Tauri
  style.css                   Тема и стили компонентов
src-tauri/
  Cargo.toml
  build.rs
  tauri.conf.json
  capabilities/default.json
  icons/{icon.png,icon.ico}
  installer/hooks.nsh         Хуки стандартного установщика Tauri
  src/
    main.rs                   IPC, единственный экземпляр, трей, выход
    service.rs                Состояние, сериализация операций, наблюдение за процессами
    bootstrap.rs              Установка вшитых компонентов с проверкой SHA-256
    updater.rs                HTTPS, зеркало сборки, проверка и атомарный кэш списка
    zapret.rs                 Списки, фильтры, аргументы и запуск winws/nfqws
    probe.rs                  Проверки HTTPS для YouTube и Discord
    dns.rs                    Cloudflare DoH, локальные UDP и TCP
    cleanup.rs                Журнал и удаление таблицы nftables
  vendor/
    assets.rs
    domains.txt
    LICENSE.zapret.txt
    windows-x86_64/{winws.exe,WinDivert.dll,WinDivert64.sys,cygwin1.dll}
    linux-x86_64/nfqws
    linux-arm64/nfqws
scripts/
  icons.mjs
  vendor.ps1
```

## Компоненты и состояние

- **Запуск без доступа к GitHub.** В приложение вшиты файлы для целевой платформы. Перед записью и запуском сверяются SHA‑256. Настройки сохраняются в `%LOCALAPPDATA%/Void` или `~/.local/share/void`. Windows хранит исполняемые компоненты в защищённом каталоге `Program Files/VOID Runtime`. Системные зависимости и драйвер требуют соответствующих прав.
- **Zapret.** На Windows запускается дочерний `winws.exe`, на Linux — `nfqws` и таблица `inet void_desktop` в nftables. При обычном выходе приложение останавливает дочерний процесс и очищает собственную таблицу. Журнал позволяет повторить очистку при следующем запуске. Для запуска Zapret нужны права на WinDivert или nftables и NFQUEUE. Служба Windows и помощник polkit пока отсутствуют.
- **Автовыбор профиля.** Windows последовательно проверяет все 22 профиля General из Flowseal. Для каждого профиля одновременно запускаются три раунда HTTPS-проверок YouTube и Discord. Профили сравниваются по времени, за которое два раунда получили ответы от обоих сервисов. На первом проходе ожидание ограничено 1,5 секунды на профиль и сокращается после первого успешного результата. Если подходящий профиль не найден, VOID повторяет проверки, которые не уложились в лимит, с ожиданием до 3 секунд. Любой профиль можно выбрать вручную.
- **Cloudflare DoH.** Включение запускает DNS-прокси на `127.0.0.1:5300` по UDP и TCP. Если порт занят или зарезервирован, оба сокета привязываются к одному свободному порту из динамического диапазона. Фактический адрес отображается в окне. Для upstream используется DNS wire format через HTTPS и TLS-проверку сертификата по IP с резервом на `1.0.0.1`. Клиенты могут обращаться непосредственно к этому адресу и порту.
- **Cloudflare WARP на Windows.** Установите официальный клиент и завершите настройку при первом запуске. В настройках VOID выберите Cloudflare → WARP. Переключатель управляет системным туннелем через `warp-cli`. Для совместной работы включите WARP, дождитесь подключения и запустите обход DPI. Туннелем управляет служба Cloudflare, поэтому при закрытии VOID он остаётся подключённым. [Установка Cloudflare WARP для Windows](https://developers.cloudflare.com/warp-client/get-started/windows/).
- **Доставка списка.** Фоновый загрузчик принимает только архив Flowseal с хешем, закреплённым в исходниках. Дополнительное зеркало можно задать при сборке переменной `VOID_FLOWSEAL_MIRROR`. При недоступности источников используется вшитый список. Новая версия списка требует обновления доверенного хеша и сборки приложения.
- **Упаковка.** Используется стандартный шаблон NSIS Tauri с хуками VOID и конфигурация пакетов Debian и AppImage. Для полноценной поставки нужны сборка и проверка установщиков на целевой ОС, отдельная служба, системная интеграция DNS и измерения размера, памяти и скорости установки.

## Источники компонентов

`scripts/vendor.ps1` воспроизводит подготовку пакета из закреплённых архивов. На Windows VOID использует `winws`, WinDivert и все профили General из Flowseal 1.10.4. VOID извлекает аргументы профилей при сборке и управляет процессом `winws`. На Linux используются `nfqws` из Zapret v72.13 и список доменов из Flowseal 2.0.0-rc2. [Flowseal 1.10.4](https://github.com/Flowseal/zapret-discord-youtube/releases/tag/1.10.4) · [Zapret v72.13](https://github.com/bol-van/zapret/releases/tag/v72.13) · [Flowseal 2.0.0-rc2](https://github.com/Flowseal/zapret-discord-youtube/releases/tag/2.0.0-rc2).
