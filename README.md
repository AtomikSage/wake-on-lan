# Wake-on-LAN

Wake computers over the network (magic packet). Web interface on localhost.

Two implementations: **Python** (`python/`) and **Rust** single-exe (`rust/`, see Releases).

## Features
- device list (name + MAC) is saved between runs (`wol_devices.json`);
- "Wake" button - sends a magic packet to the broadcast address;
- availability check: IP lookup via the ARP table + ping;
- **auto-shutdown**: close the tab - the process terminates itself after ~15 seconds.

## Run

### Python (`python/`)
Pure Python, no dependencies. `Запуск.bat` or double-click `wake_on_lan.py` - the browser opens at http://localhost:5013.

### Rust (`rust/`)
Download `wake_on_lan.exe` from Releases (or build with `cargo build --release`) and double-click it - the browser opens at http://localhost:5019. No dependencies.

---

# Wake-on-LAN

Пробуждение компьютеров по сети (magic packet). Веб-интерфейс на localhost.

Две реализации: **Python** (`python/`) и **Rust** одним exe (`rust/`, см. Releases).

## Возможности
- список устройств (имя + MAC) сохраняется между запусками (`wol_devices.json`);
- кнопка «Будить» - отправка magic-пакета на broadcast;
- проверка доступности: поиск IP по ARP-таблице + ping;
- **автовыключение**: закрыли вкладку - процесс сам завершается через ~15 секунд.

## Запуск

### Python (`python/`)
Чистый Python, без зависимостей. `Запуск.bat` или двойной клик по `wake_on_lan.py` - откроется браузер (http://localhost:5013).

### Rust (`rust/`)
Скачайте `wake_on_lan.exe` из Releases (или сберите `cargo build --release`) и запустите двойным кликом - откроется браузер на http://localhost:5019. Без зависимостей.
