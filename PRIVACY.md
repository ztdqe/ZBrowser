# Приватность — техническое описание 0.3.9 Beta

Z Browser хранит настройки, историю, закладки, данные профиля, список загрузок и состояние вкладок локально в `%LOCALAPPDATA%\ZBrowser`. WebView2 хранит свои cookies, кеш, сессии и нативные пароли отдельно в соответствующих каталогах Runtime. Собственное хранилище паролей Z использует Windows DPAPI; экспортированный CSV сам по себе не зашифрован. После импорта удалите его безопасным для вас способом.

Сайты получают обычные сетевые данные браузера (IP, заголовки, cookies, разрешённые данные устройства). Поиск и перевод используют Google; при переводе адрес страницы отправляется сервису Google Translate. При показе иконок браузер может обращаться к `/favicon.ico` соответствующего HTTPS-сайта. ChatGPT, CloudTips, расширения и OAuth взаимодействуют со своими внешними сервисами. При входе Google приложение запрашивает базовый профиль, email и аватар, которые сохраняются локально. OAuth JSON хранится в локальном профиле; токены доступа не сохраняются самим модулем OAuth.

В исходниках приложения не обнаружен отдельный сервер аналитики Z Browser, но это не означает отсутствие сетевых запросов или диагностических данных самого WebView2 и сторонних сайтов. Инкогнито не скрывает IP и не гарантирует удаление всех данных на уровне ОС. Локальная блокировка не шифрует профиль. Синхронизация через собственный облачный сервер не реализована.

Это техническое описание текущих исходников, не заключение о соблюдении требований законодательства о персональных данных.

## Filter updates (0.3.11)

When the ad blocker is enabled, the primary browser checks EasyList, EasyPrivacy and RU AdList from easylist.to and easylist-downloads.adblockplus.org. Only filter list URLs are requested; page URLs are matched locally. List caches and manually hidden selectors are stored in the local profile.

## Microsoft Defender SmartScreen

Z Browser использует Microsoft Defender SmartScreen в WebView2 и не отключает проверку репутации. SmartScreen может собирать и передавать сведения пользователя в Microsoft в соответствии с [заявлением о конфиденциальности Microsoft](https://privacy.microsoft.com/privacystatement) и [описанием конфиденциальности Microsoft Edge](https://learn.microsoft.com/en-us/microsoft-edge/privacy-whitepaper/). Подтверждение типа файла в Z касается только конкретной операции сохранения и не подтверждает безопасность файла.

### Memory and donations (0.3.12)

A local page guard reports the current page URL and a protection boolean to the browser host to avoid unloading interactive pages; field values are not collected by this guard. CloudTips is an external payment page opened only on request.

Session restoration stores tab titles, URLs, pinned/muted states and small native PNG site icons in the local browser profile. Incognito does not persist this information. No background site requests are made solely to display restored tab icons.
