# FMC Companion → Plugbay · экспериментально

Интеграция добавляет вкладку **Plugbay** в собственную iOS-сборку
[FMC Companion](https://github.com/fmctools/companion). Используется тот же
Swift-модуль, что в самостоятельном Plugbay Companion: выбранный источник
Apple Health, QR-подключение к компьютеру, отправка последних семи дней и JSON.

Это дополнение к исходникам, а не функция опубликованного FMC из App Store.
Проверяемая база интеграции — FMC
fc8f44c155e812dbd72572a2baa13855a7bc7ca0. У этой версии нет API истории
здоровья или HealthKit-интеграции. Вкладка читает Apple Health самостоятельно;
она не добавляет FMC Bluetooth-синхронизацию измерений с часов. Для появления
данных нужно, чтобы приложение часов уже записывало их в Apple Health.
Снимки подписываются фактическим источником HealthKit, а способом передачи
указывается FMC Companion. Данные остальных источников не смешиваются.

Из корня Plugbay:

~~~sh
python3 integrations/fmc/install_ios.py /path/to/fmc-companion --check
python3 integrations/fmc/install_ios.py /path/to/fmc-companion
~~~

Нужны Xcode и XcodeGen. Установщик проверяет структуру двух файлов, копирует
пакет в ios/PlugbayBridge, добавляет вкладку, HealthKit и описания разрешений,
затем запускает XcodeGen. Он не открывает конфигурацию входа, ключи,
транспорт или реализацию протокола часов. Повторный запуск не перезаписывает
уже встроенный пакет. При несовместимой версии используйте пример ниже,
сохранив свои описания разрешений.

~~~swift
import PlugbayBridgeKit

PlugbayBridgeView(transport: "FMC Companion")
    .tabItem { Label("Plugbay", systemImage: "desktopcomputer") }
~~~

Укажите локальную зависимость на пакет mobile/apple, продукт
PlugbayBridgeKit. Приложению нужны capability HealthKit,
NSHealthShareUsageDescription, NSCameraUsageDescription и
NSLocalNetworkUsageDescription. Подпись и HealthKit capability для вашего
App ID настраиваются в Xcode; учётные данные Apple установщик не читает.
В Info.plist также добавляются локальные ATS-исключения для частных IPv4,
link-local и loopback: временный сертификат проверяется самим общим
клиентом по отпечатку QR, а соединение всегда использует HTTPS. При ручном
встраивании перенесите секцию NSAppTransportSecurity из
[проекта компаньона](../../mobile/ios/project.yml), сохранив свои настройки.

После сборки: **FMC → Plugbay → Сканировать QR**, затем выбрать источник и
нажать **Отправить на компьютер**. В Plugbay на Mac/Linux приём включается
в разделе **С телефона → Подключить телефон**.

На 29 декабря 2026 года установка на указанную ревизию FMC и повторный
запуск установщика проверены. Общий Swift-модуль и самостоятельное приложение
собраны без подписи. Полная сборка FMC не подтверждена: скачивание его
внешней зависимости swift-markdown-ui завершилось сетевым сбоем.
На настоящем iPhone и часах интеграция пока не проверялась.
