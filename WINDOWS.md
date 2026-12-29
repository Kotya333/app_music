# Запуск на Windows (Windows 10/11, 64 бит)

Пошаговая установка и запуск клиента **Yandex Music Rust** на Windows.
Нужны три вещи: **Visual Studio Build Tools (C++)**, **Rust (MSVC)** и **mpv**.
Linux-пакеты (X11/GL) на Windows не нужны.

> Нужно: интернет, ~5–10 ГБ свободного места (Build Tools + Rust + папка сборки `target\`),
> обычный пользователь (админ не обязателен, но установщик Build Tools может попросить права).

---

## Шаг 1. Visual Studio Build Tools — «Desktop development with C++»

Компилятору Rust на Windows нужен линкер `link.exe`, Windows SDK и библиотеки C++.
Их поставляет не Rust, а Microsoft Build Tools. Без этого сборка падает с ошибкой
`linker link.exe not found`.

1. Откройте https://visualstudio.microsoft.com/downloads/
2. Скачайте **Build Tools for Visual Studio 2022** («Загрузить» под заголовком Tools for Visual Studio).
3. Запустите установщик и отметьте нагрузку **«Desktop development with C++»**
   (в английской версии — *Desktop development with C++*). Следите, чтобы были компоненты:
   MSVC v143, Windows 11 SDK, Universal CRT SDK.
4. Дождитесь установки и закройте все открытые терминалы.

Если у вас уже стоит Visual Studio 2019/2022 **с** этой C++-нагрузкой — шаг пропускаем.
Если Visual Studio стоит без C++ — откройте Visual Studio Installer → Modify → отметьте нагрузку.

Быстрый способ получить установщик через winget (нагрузку всё равно выбрать в нём вручную):

```powershell
winget install Microsoft.VisualStudio.2022.BuildTools
```

## Шаг 2. Rust (rustup, тулчейн MSVC)

1. Скачайте `rustup-init.exe` с https://rustup.rs и запустите его.
2. Выберите **1** — стандартную установку. Должен получиться тулчейн
   `stable-x86_64-pc-windows-msvc`.
   (Некоторые версии rustup сами предлагают доустановить Build Tools, если их нет, — соглашайтесь.)
3. **Закройте этот терминал и откройте новый PowerShell.** PATH обновляется только для новых окон.
4. Проверьте:

```powershell
rustc --version
cargo --version
rustup show
where.exe link.exe
```

Ожидается: версии rustc/cargo напечатались, активный тулчейн заканчивается на `-msvc`,
а `where.exe link.exe` показал путь внутри Visual Studio.

Если `rustc` не находится — вы открыли старое окно; откройте терминал заново.
Если тулчейн оказался `-gnu`, верните MSVC:

```powershell
rustup default stable-x86_64-pc-windows-msvc
```

## Шаг 3. mpv — звуковой движок

Приложение само звук не играет, а запускает внешний **mpv** и отдаёт ему ссылку на трек.
mpv должен быть в PATH **или** указан через переменную `MPV_BIN` (см. шаг 7).

Вариант А — winget (рекомендуется, сборка shinchiro с mpv.io):

```powershell
winget install -e --id shinchiro.mpv --accept-package-agreements --accept-source-agreements
```

Вариант Б — официальный CI-билд от разработчиков mpv:

```powershell
winget install --id mpv-player.mpv-CI.MSVC --accept-package-agreements --accept-source-agreements
```

Затем закройте и откройте PowerShell заново и проверьте:

```powershell
mpv --version
```

Вариант В — вручную: скачайте архив mpv с https://mpv.io/installation
(Windows-билд shinchiro), распакуйте, например, в `C:\mpv\`, и укажите путь
(`$env:MPV_BIN="C:\mpv\mpv.exe"`) — как в шаге 7.

## Шаг 4. Код проекта

1. Скачайте `yandex-music-rust-source.zip` из воркспейса Arena и распакуйте.
2. Распаковывайте в простой путь **без пробелов и кириллицы**, например:

```
C:\dev\yandex-music-rust
```

3. Откройте PowerShell в этой папке: в проводнике вставьте в адресную строку `C:\dev\yandex-music-rust`,
   нажмите Enter, затем введите в адресную строку `powershell` и нажмите Enter.
   Либо в уже открытом PowerShell:

```powershell
cd C:\dev\yandex-music-rust
```

## Шаг 5. Сборка и первый запуск

```powershell
cargo run --release
```

Первый раз это долго (скачивание ~100 крейтов и компиляция egui/reqwest —
обычно несколько минут). Дальше — быстро.

Или собрать только exe и запускать его:

```powershell
cargo build --release
.\target\release\yandex-music-rust.exe
```

> `cargo test` / отладочная сборка (`cargo run` без `--release`) тоже сработает,
> но release-версия работает заметно быстрее.

## Шаг 6. Токен Яндекс-аккаунта

Полные треки требуют токен и подписку Яндекс Плюс (без неё Яндекс отдаёт только 30-секундное превью,
и приложение честно покажет ошибку).

1. Откройте ссылку:
   https://oauth.yandex.ru/authorize?response_type=token&client_id=23cabbbdc6cd418abb4b39c32c41195d
2. Войдите в Яндекс-аккаунт.
3. Браузер сделает редирект — в адресной строке будет
   `...#access_token=XXXXX&token_type=bearer...`.
   Скопируйте значение после `access_token=` (до символа `&`).
4. В приложении вставьте токен в поле ввода (оно скрыто звёздочками)
   и нажмите **«Войти по токену»**.

Токен сохраняется в `%APPDATA%\yandex-music-rust\token.txt`
(например, `C:\Users\<ваше_имя>\AppData\Roaming\yandex-music-rust\token.txt`)
и отправляется только на `api.music.yandex.net`.

Проверка без GUI:

```powershell
$env:YM_TOKEN = "ВСТАВЬТЕ_ТОКЕН_СЮДА"
.\target\release\yandex-music-rust.exe --check
```

Ожидается: `OK: login=... uid=...`.
Переменная `YM_TOKEN` действует только в текущем окне PowerShell и перекрывает файл с токеном.

⚠️ Токен — это фактически пароль от аккаунта в рамках сервиса. Никому не передавайте
(в том числе не вставляйте в чаты с ИИ), не коммитьте в git.

## Шаг 7. Повседневный запуск

Проще всего — двойной клик по `target\release\yandex-music-rust.exe`
или из PowerShell в папке проекта:

```powershell
.\target\release\yandex-music-rust.exe
```

Если появляется ошибка «не запустить mpv» — сначала поставьте mpv и **перезапустите приложение**
(оно само найдёт mpv в стандартных местах установки или подхватит ffplay):

```powershell
winget install -e --id shinchiro.mpv
```

Если mpv лежит в нестандартном месте, укажите его явно:

```powershell
$env:MPV_BIN = "C:\mpv\mpv.exe"   # путь к вашему mpv.exe, только для этого окна
.\target\release\yandex-music-rust.exe
```

Чтобы не вводить каждый раз, задайте переменную пользователя один раз
(откроется в новых терминалах):

```powershell
[Environment]::SetEnvironmentVariable("MPV_BIN", "C:\mpv\mpv.exe", "User")
```

## Использование

- Поиск — строка сверху + Enter или кнопка «Найти» (треки, альбомы, исполнители).
- Клик по треку — воспроизведение; клик по альбому/исполнителю открывает его треки.
- Сердечко ♡/♥ — лайк трека; раздел «Мне нравится» и плейлисты — слева.
- Настройки → заменить токен / выйти (токен удалится с диска).

## Частые проблемы

| Симптом | Что делать |
|---|---|
| `cargo` / `rustc` не найдены | Откройте **новый** терминал после установки Rust. В крайнем случае добавьте `%USERPROFILE%\.cargo\bin` в PATH пользователя. |
| `linker link.exe not found` | Не установлен компонент C++ в Build Tools. Visual Studio Installer → Modify → «Desktop development with C++». После установки переоткройте терминал; можно также собирать из **Developer PowerShell for VS 2022** (есть в меню Пуск). |
| «не запустить mpv» / «Не найден плеер для звука» | Приложение само ищет mpv в PATH и стандартных местах установки (Program Files, WinGet, Scoop), а если не нашло — пробует ffplay. Если и его нет: `winget install -e --id shinchiro.mpv`, затем **переоткройте приложение** (не только терминал). Либо задайте путь: `$env:MPV_BIN="полный путь к mpv.exe"`. |
| `HTTP 401` / «токен не подходит» | Токен истёк или вставлен с обрезкой. Получите заново (шаг 6) и вставьте в Настройках. |
| `HTTP 451 Unavailable For Legal Reasons` | IP/страна сети не обслуживается Яндекс Музыкой. Попробуйте VPN с IP страны, где сервис работает. |
| Играют только 30 секунд / ошибка про превью | Нужна активная подписка Яндекс Плюс на аккаунте токена. |
| `cargo build` падает на загрузке крейтов | Интернет/прокси/антивирус. Повторите; при корпоративном прокси настройте `cargo` как обычно (HTTP_PROXY). |
| Нет места на диске | `cargo clean` в папке проекта удалит `target\` (пересоберётся при следующем запуске). |

## Известные ограничения Windows-версии v1

- Воспроизведение, поиск, библиотека и переключение треков (клик по треку, кнопки ⏮/⏭
  перезапускают mpv) работают.
- Управление mpv на Windows идёт через именованный канал (Named Pipe):
  пауза, перемотка, громкость, позиция и автопереход к следующему треку работают с настоящим mpv.
  Если mpv не найден, приложение само ищет его в стандартных местах
  (Program Files, WinGet, Scoop) и при отсутствии играет через запасной ffplay —
  у ffplay паузы/перемотки нет, доступно только переключение треков.
- Lossless (FLAC), «Моя волна» и тексты песен пока не реализованы (см. README).

## Обновление и удаление

- Обновить код: заменить файлы проекта новыми, затем снова `cargo run --release`.
- Удалить приложение: удалить папку проекта и `%APPDATA%\yandex-music-rust`.
  Rust и mpv при желании удаляются обычными деинсталляторами winget/установщиков.

## Дисклеймер

Проект использует неофициальный API Яндекс Музыки, который может меняться без уведомления.
Используйте на свой риск и в соответствии с условиями сервиса.
