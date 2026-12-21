#!/usr/bin/env bash
# FST — Discord caseiro v2 (Linux/macOS)
set -e
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"

if ! command -v cargo >/dev/null 2>&1; then
  echo "[ERRO] O Rust (cargo) não foi encontrado."
  echo "Instale uma única vez em https://rustup.rs e rode este script de novo."
  exit 1
fi

# Rede local explícita (2.9.3): modo casa/LAN, HTTP puro na rede.
export FST_LAN="${FST_LAN:-1}"
echo "[AVISO] Rede local ABERTA neste modo (HTTP puro). Para amigos de fora, use ./iniciar-com-link.sh (HTTPS, rede local fechada)."
echo "=================================================="
echo "  FST — Discord caseiro v2"
echo "  Você:           http://localhost:${FST_PORT:-3000}"
echo "  Amigos na rede: http://SEU-IP-LOCAL:${FST_PORT:-3000}"
echo "  Deixe este terminal aberto. Encerrar: Ctrl+C"
echo "=================================================="

( sleep 6
  if command -v xdg-open >/dev/null 2>&1; then xdg-open "http://localhost:${FST_PORT:-3000}" >/dev/null 2>&1 || true
  elif command -v open >/dev/null 2>&1; then open "http://localhost:${FST_PORT:-3000}" || true
  fi ) &

exec cargo run --release
