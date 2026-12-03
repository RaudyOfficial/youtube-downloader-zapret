# YouTube Downloader (zapret + DoH)

Кроссплатформенный портативный загрузчик видео с YouTube в терминальном интерфейсе.
На Windows обходит блокировки ТСПУ/DPI через [Flowseal/zapret](https://github.com/Flowseal/zapret-discord-youtube), на Linux и macOS работает напрямую.

**Текущая версия: 2.1.0** — полностью на Rust (один бинарник, без Python и PowerShell).

## Что нового в 2.0

- Весь код переписан на Rust: быстрый старт, один исполняемый файл, никаких зависимостей вроде Python.
- Тот же тёмный TUI: блочный логотип YT-DLP, поле ссылки, кнопки качества, логи и прогресс-бар.
- Кроссплатформенность: Windows, Linux, macOS (zapret — только Windows).
- DoH-прокси встроен в приложение.
- На Windows программа сама запрашивает права администратора (UAC), если их нет.
- Старая PowerShell-версия осталась в теге `v1.3.0`.

## Структура проекта

```
YT-DZ/
├─ run.cmd              запуск на Windows (главный файл — просто запустить)
├─ run.sh               запуск на Linux/macOS
├─ yt-dz.exe            собранный бинарник (не входит в репозиторий)
├─ tools/               сюда кладутся yt-dlp и ffmpeg
├─ zapret/              Flowseal zapret 2.0.0 (стратегия ALT11, только Windows)
├─ app/                 исходники Rust (нужны только для сборки)
│  ├─ Cargo.toml
│  ├─ Cargo.lock
│  └─ src/
│     ├─ main.rs        запуск, права администратора, цикл событий
│     ├─ app.rs         состояние интерфейса
│     ├─ ui.rs          отрисовка TUI
│     ├─ download.rs    запуск yt-dlp и разбор прогресса
│     ├─ proxy.rs       локальный HTTP-прокси
│     ├─ doh.rs         DNS-over-HTTPS
│     ├─ zapret.rs      запуск/остановка winws2.exe (Windows)
│     ├─ platform.rs    пути, ffmpeg, UAC
│     ├─ config.rs      чтение config.json
│     └─ theme.rs       палитра
├─ config.json          свой путь загрузки (создаётся при первом запуске)
├─ docs/                референс дизайна
├─ VERSION
├─ CHANGELOG.md
├─ README.md
├─ LICENSE
└─ .gitignore
```

## Быстрый старт (Windows)

1. Склонируйте репозиторий или скачайте ZIP и распакуйте в любую папку.
2. **yt-dlp.exe** (не входит в репозиторий из-за размера) — [скачать](https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe) и положить в `tools\`.
3. **FFmpeg** — установить в `C:\ffmpeg\bin` или положить `ffmpeg.exe`, `ffplay.exe`, `ffprobe.exe` в `tools\ffmpeg\`.
4. Запустить `run.cmd` (двойной клик). При первом запуске он соберёт `yt-dz.exe`, если Rust установлен; готовый `yt-dz.exe` можно положить рядом вручную.
5. Программа сама запросит права администратора — они нужны zapret.
6. Вставьте ссылку (`Ctrl+V`), нажмите **Tab**, выберите качество стрелками **← →** и нажмите **Enter**.
7. Готовое видео появится в папке **Загрузки / Downloads**.

## Linux и macOS

```sh
./run.sh
```

Нужны `yt-dlp` и `ffmpeg` в `PATH` (или положите их в `tools/`). zapret на этих системах не используется и права root не требуются.

## Управление

| Клавиша | Действие |
|---|---|
| ввод с клавиатуры / **Ctrl+V** | ссылка на видео |
| **Tab** | переключение режима: ссылка ⇄ качество |
| **← →** | выбор качества (в режиме «качество») |
| **Enter** | начать скачивание (работает в обоих режимах) |
| **Esc** / Ctrl+C | выход |

## Путь загрузки

По умолчанию видео сохраняются в системную папку **Загрузки**. Чтобы указать свою:

- отредактируйте `config.json` в папке программы:

  ```json
  {
    "download_dir": "D:\\Video"
  }
  ```

- или укажите путь разово:

  ```sh
  yt-dz.exe --dir "D:\Video"
  ```

`config.json` создаётся автоматически при первом запуске и не попадает в Git. Относительный путь считается от папки программы.

## Как это работает

- **zapret 2.0.0** (`winws2.exe`, стратегия ALT11) обходит DPI-блокировку трафика к YouTube на Windows.
- Обычный DNS в России подменяется ТСПУ, поэтому встроенный **DoH-прокси** разрешает домены через DNS-over-HTTPS (Google/Cloudflare). yt-dlp ходит через `--proxy http://127.0.0.1:<порт>`.
- После скачивания прокси продолжает работать до выхода из программы, а zapret останавливается, только если его запустила сама программа.
- Если zapret уже был запущен вами — он останется работать.

## Сборка из исходников

Нужен стабильный Rust (1.75+):

```sh
cargo build --release --manifest-path app/Cargo.toml
```

Бинарник: `app/target/release/yt-dz` (Linux/macOS) или `app/target/release/yt-dz.exe` (Windows). Скрипты `run.cmd` / `run.sh` собирают и копируют его автоматически. Папка `app/target` — кэш сборки, её можно удалять.

Проверка окружения без запуска интерфейса:

```sh
yt-dz --check
```

## Требования

- Windows 10/11, Linux или macOS
- **Права администратора** — только на Windows, для zapret (WinDivert)
- [yt-dlp](https://github.com/yt-dlp/yt-dlp) — в `tools\` или в `PATH`
- **FFmpeg** — в `C:\ffmpeg\bin`, `tools\ffmpeg\` или в `PATH`
- Rust — только для сборки

## Если что-то не работает

- Убедитесь, что антивирус не блокирует `winws2.exe` и `yt-dlp`.
- Если пишет, что не найден `ffmpeg` — установите его в `C:\ffmpeg\bin` или в `tools\ffmpeg\`.
- Если zapret не запускается — запустите `run.cmd` от имени администратора и проверьте, что в `zapret\` есть `general (ALT11).bat`, `bin\` и `lua\`.
- Проверить DNS, прокси и зависимости: `yt-dz --check`.
- На Linux/macOS ускорять ничего не нужно: zapret не используется.

## Версии

- `v1.0.0` — первая версия (PowerShell, однократный запуск)
- `v1.1.0` — TUI-меню (PowerShell)
- `v1.2.0` — тёмный интерфейс по референсу (PowerShell)
- `v1.2.1` — живая перерисовка ввода, режимы Tab (PowerShell)
- `v1.2.2` — логотип без красной иконки (PowerShell)
- `v1.3.0` — zapret 2.0.0 (PowerShell)
- `v2.0.0` — переписан на Rust, кроссплатформенность, встроенный DoH-прокси
- `v2.0.1` — чистая структура: исходники в `app/`, без кэша сборки в корне
- `v2.1.0` — путь загрузки (`config.json`, `--dir`), выше поле ввода, исправлена вставка после скачивания

```sh
git tag
git checkout v1.3.0   # вернуться к PowerShell-версии
git checkout main     # обратно к Rust
```

## Используемые проекты

- [yt-dlp](https://github.com/yt-dlp/yt-dlp) — скачивание видео.
- [zapret-discord-youtube](https://github.com/Flowseal/zapret-discord-youtube/) — обход блокировок ТСПУ/DPI на Windows.
- [FFmpeg](https://www.ffmpeg.org/) — склейка видео и аудиодорожек.
- [Ratatui](https://ratatui.rs/) / [Crossterm](https://github.com/crossterm-rs/crossterm) — терминальный интерфейс.

Все проекты — программы с открытым исходным кодом.
