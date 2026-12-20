# Wake-on-LAN

Wake computers over the network (magic packet). Web interface on localhost, pure Python with no dependencies.

## Features
- device list (name + MAC) is saved between runs;
- "Wake" button — sends a magic packet to the broadcast address;
- availability check: IP lookup via the ARP table + ping;
- **auto-shutdown**: close the tab — the process terminates itself after ~15 seconds.

## Run
`Запуск.bat` or double-click `wake_on_lan.py` → the browser opens (http://localhost:5013).

---

# Wake-on-LAN

Включение компьютеров по сети (magic packet). Веб-интерфейс на localhost, чистый Python без зависимостей.

## Возможности
- список устройств (имя + MAC) сохраняется между запусками;
- кнопка «Разбудить» — отправка magic-пакета на broadcast;
- проверка доступности: поиск IP по ARP-таблице + ping;
- **автовыключение**: закрыли вкладку — процесс сам завершается через ~15 секунд.

## Запуск
`Запуск.bat` или двойной клик по `wake_on_lan.py` → откроется браузер (http://localhost:5013).
