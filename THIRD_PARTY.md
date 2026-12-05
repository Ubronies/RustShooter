# Сторонние компоненты

Исходный код RustShooter — под MIT (см. `LICENSE`). Готовый exe собран со следующими библиотеками.

| Библиотека | Для чего | Лицензия |
|---|---|---|
| [Slint](https://slint.dev) | окна и интерфейс | Royalty-free 2.0 (выбрана для сборки), GPL-3.0 или коммерческая |
| [windows-capture](https://github.com/NiiightmareXD/windows-capture) | устройство Direct3D 11 для захвата экрана | MIT |
| [windows](https://github.com/microsoft/windows-rs), windows-sys | Win32 и WinRT: DXGI, OCR, диалоги, реестр | MIT или Apache-2.0 |
| [image](https://github.com/image-rs/image) | PNG, JPEG, WebP | MIT или Apache-2.0 |
| [tiny-skia](https://github.com/linebender/tiny-skia) | рисование пометок | BSD-3-Clause |
| [ab_glyph](https://github.com/alexheretic/ab-glyph) | текст на пометках | Apache-2.0 |
| [arboard](https://github.com/1Password/arboard) | буфер обмена | MIT или Apache-2.0 |
| chrono, serde, serde_json | дата в имени файла, настройки | MIT или Apache-2.0 |

Полный список зависимостей с лицензиями: `cargo tree` и `Cargo.lock`.

Slint по Royalty-free License требует показать, что приложение сделано на Slint, — это делает упоминание в README.

Иконки панели редактора (`ui/icons/`) нарисованы для этого проекта. Иконки меню — шрифт Segoe Fluent Icons из Windows, в программу не входит.
