# -*- coding: utf-8 -*-
"""
Wake-on-LAN — будим компьютеры по сети. Список устройств, проверка доступности.
Веб-интерфейс: http://localhost:5013
Закрыли вкладку браузера — утилита выключается сама (heartbeat, ~15 сек).
"""
import ctypes
import json
import os
import re
import socket
import subprocess
import sys
import threading
import time
import webbrowser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = 5013
HEARTBEAT_TIMEOUT_SEC = 15
last_heartbeat = time.time()

WOL_FILE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "wol_devices.json")


def hide_console():
    if sys.platform.startswith("win"):
        try:
            ctypes.windll.user32.ShowWindow(ctypes.windll.kernel32.GetConsoleWindow(), 0)
        except Exception:
            pass


def wol_load():
    try:
        with open(WOL_FILE, encoding="utf-8") as fh:
            return json.load(fh)
    except Exception:
        return []


def wol_save(devices):
    with open(WOL_FILE, "w", encoding="utf-8") as fh:
        json.dump(devices, fh, ensure_ascii=False, indent=2)


def valid_mac(mac):
    return re.fullmatch(r"[0-9A-Fa-f]{2}([-:]?[0-9A-Fa-f]{2}){5}", mac or "") is not None


def wake(mac):
    mac_clean = re.sub(r"[-:]", "", mac)
    packet = bytes.fromhex("FF" * 6 + mac_clean * 16)
    sent = 0
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
        s.setsockopt(socket.SOL_SOCKET, socket.SO_BROADCAST, 1)
        sent += s.sendto(packet, ("255.255.255.255", 9))
    return sent


def arp_table():
    r = subprocess.run(["arp", "-a"], capture_output=True, text=True, encoding="cp866",
                       errors="replace", creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    table = {}
    for m in re.finditer(r"(\d+\.\d+\.\d+\.\d+)\s+([0-9a-fA-F]{2}[-:][0-9a-fA-F-:]+)", r.stdout):
        table[m.group(1)] = m.group(2).replace("-", "").upper()
    return table


def ping_once(ip):
    r = subprocess.run(["ping", "-n", "1", "-w", "400", ip], capture_output=True, text=True,
                       encoding="cp866", errors="replace",
                       creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    m = re.search(r"(?:время|time)[=<]\s*(\d+)\s*(?:мс|ms)", r.stdout, re.IGNORECASE)
    return int(m.group(1)) if m else None


HTML = r"""<!DOCTYPE html>
<html lang="ru"><head><meta charset="utf-8"><title>Wake-on-LAN</title>
<style>
  * { margin:0; padding:0; box-sizing:border-box; font-family:'Segoe UI',system-ui,sans-serif; }
  body { min-height:100vh; background: radial-gradient(1200px 600px at 20% 10%, #1b2a4a 0%, #0d1117 55%); color:#e6edf3; padding:24px; display:flex; justify-content:center; }
  .wrap { width:100%; max-width:760px; }
  .card { background:rgba(22,27,34,.92); border:1px solid #30363d; border-radius:16px; padding:28px; box-shadow:0 20px 60px rgba(0,0,0,.5); backdrop-filter:blur(8px); margin-bottom:16px; }
  h1 { font-size:22px; color:#79c0ff; margin-bottom:4px; }
  .sub { color:#8b949e; font-size:13px; margin-bottom:20px; }
  label { font-size:12px; color:#8b949e; text-transform:uppercase; letter-spacing:.5px; display:block; margin-bottom:6px; }
  input[type=text] { width:100%; padding:10px 12px; background:#0d1117; border:1px solid #30363d; border-radius:8px; color:#e6edf3; font-size:14px; font-family:Consolas,monospace; margin-bottom:12px; }
  input[type=text]:focus { outline:none; border-color:#388bfd; }
  .row2 { display:flex; gap:10px; } .row2 > div { flex:1; }
  button.go { padding:12px 22px; border:none; border-radius:10px; font-size:15px; font-weight:600; cursor:pointer; color:#fff; background:linear-gradient(135deg,#1f6feb,#388bfd); transition:.15s; margin-right:8px; }
  button.go:hover { background:linear-gradient(135deg,#388bfd,#58a6ff); }
  button.ghost { padding:12px 18px; background:#21262d; border:1px solid #30363d; border-radius:10px; color:#c9d1d9; font-size:14px; cursor:pointer; }
  button.ghost:hover { background:#30363d; }
  .err { color:#f85149; font-size:14px; margin-top:10px; }
  .ok-msg { color:#3fb950; font-size:14px; margin-top:10px; }
  table { width:100%; border-collapse:collapse; font-size:13.5px; margin-top:14px; }
  th { text-align:left; color:#8b949e; font-weight:600; font-size:11.5px; text-transform:uppercase; letter-spacing:.5px; padding:8px 6px; border-bottom:1px solid #30363d; }
  td { padding:8px 6px; border-bottom:1px solid #21262d; font-family:Consolas,monospace; }
  td button { padding:5px 12px; font-size:12.5px; background:#21262d; border:1px solid #30363d; color:#c9d1d9; border-radius:7px; cursor:pointer; margin-right:6px; }
  td button:hover { border-color:#58a6ff; color:#fff; }
  .online { color:#3fb950; } .offline { color:#8b949e; }
  .empty { color:#8b949e; font-size:14px; text-align:center; padding:20px; }
</style></head><body>
<div class="wrap">
<div class="card">
  <h1>Wake-on-LAN</h1>
  <div class="sub">Разбудить компьютер по сети. Устройства сохраняются между запусками · всё локально (127.0.0.1)</div>
  <div class="row2">
    <div><label>Имя устройства</label><input type="text" id="name" placeholder="Домашний ПК"></div>
    <div><label>MAC-адрес</label><input type="text" id="mac" placeholder="AA:BB:CC:DD:EE:FF"></div>
  </div>
  <button class="go" onclick="add()">Добавить</button>
  <button class="ghost" onclick="checkAll()">Проверить всех</button>
  <div class="err" id="err"></div>
  <div class="ok-msg" id="okmsg"></div>
</div>
<div class="card" id="out"><div class="empty">Список пуст — добавьте первое устройство</div></div>
</div>
<script>
async function list(){
  const r = await (await fetch('/api/list')).json();
  const box = document.getElementById('out');
  if(!r.devices.length){ box.innerHTML = '<div class="empty">Список пуст — добавьте первое устройство</div>'; return; }
  box.innerHTML = '<table><tr><th>Имя</th><th>MAC</th><th>Статус</th><th></th></tr>' + r.devices.map(d =>
    `<tr><td>${d.name}</td><td>${d.mac}</td><td id="st-${d.mac.replace(/[^0-9A-Fa-f]/g,'')}" class="offline">—</td>` +
    `<td><button onclick="wake('${d.mac}')">Разбудить</button>` +
    `<button onclick="check('${d.mac}')">Пинг</button>` +
    `<button onclick="remove_('${d.mac}')">Удалить</button></td></tr>`).join('') + '</table>';
}
async function add(){
  const name = document.getElementById('name').value.trim();
  const mac = document.getElementById('mac').value.trim();
  const r = await (await fetch('/api/add', {method:'POST', headers:{'Content-Type':'application/json'},
    body: JSON.stringify({name, mac})})).json();
  document.getElementById('err').textContent = r.error || '';
  if(!r.error){ document.getElementById('name').value=''; document.getElementById('mac').value=''; list(); }
}
async function remove_(mac){
  await fetch('/api/remove', {method:'POST', headers:{'Content-Type':'application/json'}, body: JSON.stringify({mac})});
  list();
}
async function wake(mac){
  const r = await (await fetch('/api/wake', {method:'POST', headers:{'Content-Type':'application/json'}, body: JSON.stringify({mac})})).json();
  document.getElementById('err').textContent = r.error || '';
  document.getElementById('okmsg').textContent = r.error ? '' : `Magic-пакет отправлен (${r.bytes} байт)`;
}
async function check(mac){
  const r = await (await fetch('/api/check', {method:'POST', headers:{'Content-Type':'application/json'}, body: JSON.stringify({mac})})).json();
  const el = document.getElementById('st-' + mac.replace(/[^0-9A-Fa-f]/g,''));
  if(el){ el.textContent = r.alive ? `в сети (${r.ms} мс)` : 'не отвечает'; el.className = r.alive ? 'online' : 'offline'; }
}
async function checkAll(){
  const r = await (await fetch('/api/list')).json();
  for(const d of r.devices){ check(d.mac); }
}
list();
setInterval(()=>fetch('/api/heartbeat'), 3000);
</script></body></html>"""


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def _json(self, obj):
        data = json.dumps(obj, ensure_ascii=False).encode("utf-8")
        self.send_response(200)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(data)

    def _body(self):
        n = int(self.headers.get("Content-Length", 0) or 0)
        return json.loads(self.rfile.read(n).decode("utf-8")) if n else {}

    def do_GET(self):
        global last_heartbeat
        path = self.path.split("?")[0]
        if path == "/":
            last_heartbeat = time.time()
            data = HTML.encode("utf-8")
            self.send_response(200)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)
        elif path == "/api/heartbeat":
            last_heartbeat = time.time()
            self._json({"ok": True})
        elif path == "/api/list":
            self._json({"devices": wol_load()})
        else:
            self.send_response(404)
            self.end_headers()

    def do_POST(self):
        path = self.path.split("?")[0]
        req = self._body()

        if path == "/api/add":
            name = req.get("name", "").strip()
            mac = req.get("mac", "").strip()
            if not name:
                self._json({"error": "Введите имя"})
                return
            if not valid_mac(mac):
                self._json({"error": "Некорректный MAC-адрес"})
                return
            mac_norm = mac.upper().replace("-", ":")
            devices = [d for d in wol_load() if d["mac"].upper() != mac_norm]
            devices.append({"name": name, "mac": mac_norm})
            wol_save(devices)
            self._json({"ok": True})

        elif path == "/api/remove":
            mac = req.get("mac", "").upper()
            wol_save([d for d in wol_load() if d["mac"].upper() != mac])
            self._json({"ok": True})

        elif path == "/api/wake":
            mac = req.get("mac", "")
            if not valid_mac(mac):
                self._json({"error": "Некорректный MAC"})
                return
            self._json({"ok": True, "bytes": wake(mac)})

        elif path == "/api/check":
            mac = req.get("mac", "")
            device = next((d for d in wol_load() if d["mac"].upper() == mac.upper()), None)
            ip = None
            if device:
                mac_clean = device["mac"].replace(":", "").upper()
                for ip_addr, mac_addr in arp_table().items():
                    if mac_addr == mac_clean:
                        ip = ip_addr
                        break
            if not ip:
                self._json({"alive": False})
                return
            ms = ping_once(ip)
            self._json({"alive": ms is not None, "ms": ms})

        else:
            self.send_response(404)
            self.end_headers()


def main():
    hide_console()
    webbrowser.open(f"http://localhost:{PORT}")

    def watchdog():
        while True:
            time.sleep(3)
            if time.time() - last_heartbeat > HEARTBEAT_TIMEOUT_SEC:
                os._exit(0)

    threading.Thread(target=watchdog, daemon=True).start()
    ThreadingHTTPServer(("127.0.0.1", PORT), Handler).serve_forever()


if __name__ == "__main__":
    main()
