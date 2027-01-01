#!/bin/bash
# Instala o actualiza el servidor del multijugador en Ubuntu. Uso: sudo bash instalar.sh [PUERTO]
# Va junto a servidor-online (compilado para Linux), reloaded-online.service y reloaded-online.socket.
# Los datos (clave del servidor, cuentas y registro) quedan en /var/lib/reloaded-online y no se tocan al actualizar.
set -euo pipefail
cd "$(dirname "$0")"
PUERTO="${1:-27990}"
[ "$(id -u)" = 0 ] || { echo "Hay que usar sudo."; exit 1; }
[[ "$PUERTO" =~ ^[0-9]+$ ]] && [ "$PUERTO" -ge 1024 ] && [ "$PUERTO" -le 65535 ] || { echo "Puerto no válido."; exit 1; }
for f in servidor-online reloaded-online.service reloaded-online.socket; do [ -f "$f" ] || { echo "Falta $f"; exit 1; }; done

id reloaded >/dev/null 2>&1 || useradd --system --no-create-home --shell /usr/sbin/nologin reloaded
systemctl stop reloaded-online.service reloaded-online.socket 2>/dev/null || true
install -m 755 servidor-online /usr/local/bin/servidor-online
sed "s/@PUERTO@/$PUERTO/" reloaded-online.service > /etc/systemd/system/reloaded-online.service
install -m 644 reloaded-online.socket /etc/systemd/system/reloaded-online.socket
systemctl daemon-reload
systemctl enable --now reloaded-online.socket reloaded-online.service

# Las imágenes de Ubuntu de Oracle rechazan todo menos SSH: la regla va delante de ese rechazo. No se quita ninguna.
if command -v iptables >/dev/null; then
  iptables -C INPUT -p tcp --dport "$PUERTO" -j ACCEPT 2>/dev/null || iptables -I INPUT 1 -p tcp --dport "$PUERTO" -j ACCEPT
  if command -v netfilter-persistent >/dev/null; then netfilter-persistent save >/dev/null
  else echo "OJO: la regla del puerto no se guarda al reiniciar (falta netfilter-persistent)."; fi
fi

sleep 2
systemctl is-active --quiet reloaded-online.service || { journalctl -u reloaded-online -n 20 --no-pager; exit 1; }
echo "Servidor abierto en el puerto $PUERTO. Línea para servidor.txt, cambiando DIRECCIÓN por la IP pública:"
journalctl -u reloaded-online -n 30 -o cat --no-pager | grep "^DIRECCIÓN:" | tail -1
echo "Órdenes:  echo jugadores | sudo tee /run/reloaded-online.ordenes    Respuestas:  journalctl -u reloaded-online -f"
