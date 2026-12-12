<p align="center">
  <img src="assets/logo.png" width="112" alt="Z Browser logo">
</p>

# Z Browser

**Минималистичный браузер для Windows · by ztdqe**

Версия **0.3.11 Beta** · Rust + Wry + Microsoft Edge WebView2 · Windows x64

Z Browser — самостоятельная оболочка браузера на Rust с движком Chromium через WebView2. Чёрно-белый интерфейс, привычная работа с вкладками и автоматическая выгрузка неактивных страниц. Это независимый экспериментальный проект, не продукт Microsoft, Google или Opera.

## Возможности

- Настраиваемая боковая панель, история, закладки и быстрый доступ.
- Вкладки с иконками, фоновой загрузкой, перетаскиванием, восстановлением и отключением звука.
- Нативное предпочтение тёмной темы и отдельное принудительное затемнение сайтов.
- Автоматическая выгрузка неактивных вкладок и защита нужных вкладок от выгрузки.
- Менеджер загрузок, масштабирование страниц, перевод через Google Translate.
- Локальный профиль с аватаром, экспериментальный вход через Google, панель ChatGPT.
- Локальная блокировка интерфейса, режим инкогнито, импорт данных и отдельное DPAPI-хранилище паролей.
- Поддержка совместимых распакованных Chromium-расширений и экспериментальная установка CRX.
- Звуковые наборы, собственные WAV, настройка громкости, запуск вместе с Windows по желанию.

## Установка

После появления проверенной сборки в **Releases** скачай `ZBrowser-0.3.11-windows-x64.zip`, распакуй и запусти `Z Browser.exe`. Rust и Visual Studio пользователям не нужны. EXE запускается без консоли: вместо неё появляется компактная анимированная заставка. BUILD.bat предназначен только для разработчиков. Нужен актуальный [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). Целевая платформа — Windows 10/11 x64; перед публичным выпуском следует проверить обе системы. Пока приложение не подписано цифровой подписью, поэтому Windows может показывать предупреждение. Не отключай системную защиту ради запуска неизвестного EXE.

## Сборка из исходников

Полный проект содержится в этом репозитории. Предыдущие версии не требуются.

На Windows запусти `BUILD.bat` (может предложить установку Rust и Microsoft C++ Build Tools). После успешной сборки EXE будет в `dist/`. Для ручной сборки в Developer PowerShell for VS с Rust MSVC:

```powershell
cargo generate-lockfile # если Cargo.lock отсутствует или устарел
cargo build --locked --release --target x86_64-pc-windows-msvc
```

GitHub Actions автоматически проверяет исходники и пытается собрать Windows x64. Инструкции публикации: [RELEASE.md](RELEASE.md). История изменений: [CHANGELOG.md](CHANGELOG.md).

## Google-профиль

В этой публичной сборке OAuth-секреты не встраиваются. Для экспериментального входа загрузи собственный JSON клиента **Desktop app** в настройках профиля; вход выполняется во внешнем Microsoft Edge через PKCE и локальный callback. Если OAuth-проект находится в тестовом режиме, добавь аккаунт к разрешённым тестовым пользователям. Синхронизации паролей/закладок Chrome нет. Локальный профиль работает без регистрации. Общедоступный вход одним нажатием требует отдельной настройки и проверки перед выпуском.

## Ограничения бета-версии

Нативная сборка и реальные сценарии Windows требуют тестирования. Принудительное затемнение может конфликтовать с некоторыми сайтами; его можно выключить. Не все расширения Chrome поддерживаются. При переносе вкладки между окнами страница может перезагрузиться; состояние и история дополнительных окон синхронизируются не полностью. Хранилище Z не перечисляет пароли WebView2. Блокировка интерфейса не шифрует весь профиль. Z Browser не является анонимным браузером и не заменяет Tor.

[Приватность](PRIVACY.md) · [Безопасность](SECURITY.md) · [Лицензирование](LICENSE-NOTICE.md)

## Поддержка разработки

[DonationAlerts / ztdqe](https://www.donationalerts.com/r/ztdqe)

### 0.3.11

Новый фильтр рекламы загружает EasyList, EasyPrivacy и RU AdList после запуска при включённом блокировщике. После первой загрузки списков обнови уже открытые страницы. Ручное скрытие элементов доступно через щит. Скриптовые фильтры и некоторые рекламные форматы не поддерживаются. Внешние ссылки направляются в главное обычное окно; при полной панели вкладок или блокировке ожидают освобождения места/разблокировки. Перетаскивание скачанного файла выполняет копирование, а не удаление оригинала.

### Downloads (0.3.11 revision 5)

Z Browser uses its own download progress and history UI and no longer opens the default WebView2 download panel from any button. For EXE/MSI/MSIX saves from HTTPS pages, supported WebView2 runtimes can delegate the file-type warning to Z's own confirmation dialog. The user must approve each file explicitly; cancellation or closing/locking the browser denies the pending request. This replaces only the file-type decision for that operation, not SmartScreen or Windows antivirus. Other file types, older runtimes and other security mechanisms may still show runtime or OS warnings. Network interruptions can resume when WebView2 permits it. The “Обновить статус” button refreshes the real state; only engine-confirmed completed files can be opened or dragged. A file already on disk is not proof of completion. Reported security/policy blocks remain blocked. A downloading tab cannot be closed or detached until the operation finishes or is cancelled.
