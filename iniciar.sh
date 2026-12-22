#!/usr/bin/env bash
# FST — Discord caseiro v2 (Linux/macOS), modo casa/LAN.
# Etapa D (64): respeita FST_PORT, avisa/pede senha da LAN e so
# anuncia "no ar" (e abre o navegador) depois que /api/health
# responde — antes anunciava e abria no escuro apos 6s fixos.
set -u
cd "$(dirname "$0")" || exit 1
# HOME ausente (cron/systemd) nao derruba com set -u (item 40).
[ -n "${HOME:-}" ] && export PATH="$HOME/.cargo/bin:$PATH"
PORTA="${FST_PORT:-3000}"
case "$PORTA" in ''|*[!0-9]*) echo "[ERRO] FST_PORT invalida (numero 1-65535)."; exit 1 ;; esac
# Zeros a esquerda fora (03000 = 3000) e gigante recusado sem
# erro do test (porta octal/overflow nao existe aqui).
while [ "${#PORTA}" -gt 1 ] && [ "${PORTA#0}" != "$PORTA" ]; do PORTA="${PORTA#0}"; done
if [ "${#PORTA}" -gt 5 ] || [ "$PORTA" -lt 1 ] || [ "$PORTA" -gt 65535 ]; then
  echo "[ERRO] FST_PORT fora da faixa 1-65535."
  exit 1
fi
if ! command -v curl >/dev/null 2>&1; then
  echo "[ERRO] O curl nao foi encontrado (ele confirma o servidor)."
  echo "Instale o curl e rode este script de novo."
  exit 1
fi

if ! command -v cargo >/dev/null 2>&1; then
  echo "[ERRO] O Rust (cargo) não foi encontrado."
  echo "Instale uma única vez em https://rustup.rs e rode este script de novo."
  exit 1
fi

# Trust proxy herdado nunca vale aqui (26): cliente da LAN
# forjaria X-Forwarded-For e furaria rate-limit/IP.
if [ -n "${FST_TRUST_PROXY:-}" ]; then
  echo "[AVISO] FST_TRUST_PROXY do ambiente ignorado neste modo (so vale no kit nuvem atras do Caddy)."
fi
unset FST_TRUST_PROXY
# Rede local explícita (2.9.3): modo casa/LAN, HTTP puro na rede.
export FST_LAN="${FST_LAN:-1}"
export FST_PORT="$PORTA"
# Pos-2.28.0 item 25: quem manda no bind e FST_BIND herdado (o
# servidor prefere ele ao FST_LAN). Anunciar LAN aberta com
# FST_BIND=127.0.0.1 herdado mandava amigo tentar IP que nao
# escuta; FST_BIND=0.0.0.0 com FST_LAN=0 escondia LAN aberta.
LAN_ABERTA=0
LAN_ENDERECO="SEU-IP-LOCAL"
if [ -n "${FST_BIND:-}" ]; then
  case "$FST_BIND" in
    0.0.0.0|::) LAN_ABERTA=1 ;;
    127.0.0.1|::1) LAN_ABERTA=0 ;;
    *) LAN_ABERTA=1; LAN_ENDERECO="$FST_BIND" ;;
  esac
else
  case "$(printf '%s' "$FST_LAN" | tr '[:upper:]' '[:lower:]')" in
    1|true|sim|yes) LAN_ABERTA=1 ;;
  esac
fi
# Aviso so quando a LAN esta mesmo aberta (item 42).
if [ "$LAN_ABERTA" = "1" ]; then
  echo "[AVISO] Rede local ABERTA neste modo (HTTP puro). Para amigos de fora, use ./iniciar-com-link.sh (HTTPS, rede local fechada)."
elif [ -n "${FST_BIND:-}" ]; then
  echo "[AVISO] FST_BIND=$FST_BIND herdado do ambiente: rede local FECHADA (so este PC), mesmo neste modo. Apague FST_BIND p/ abrir a LAN."
fi
# Health de verdade (item 35): corpo do FST, nao qualquer 200.
saude_fst() {
  # --noproxy: health local nunca vai pelo proxy do ambiente.
  curl -q -fsS --noproxy '*' --max-time "$2" "$1" 2>/dev/null \
    | grep -q '"status"[[:space:]]*:[[:space:]]*"ok"'
}

# Senha da LAN (item 64): sem FST_SENHA, qualquer um no Wi-Fi entra
# so com apelido. Oferece definir oculta; Enter pula com aviso.
if [ -z "${FST_SENHA:-}" ] && [ -t 0 ]; then
  senha_tmp=""
  IFS= read -rsp "Senha do servidor na rede local (oculta; Enter = sem senha): " senha_tmp || senha_tmp=""
  echo
  if [ -n "$senha_tmp" ]; then
    FST_SENHA="$senha_tmp"
    export FST_SENHA
    echo "Senha definida para esta ligação (amigos da rede digitam ao entrar)."
  else
    echo "[AVISO] Sem senha: qualquer pessoa na sua rede local entra só com apelido."
  fi
  unset senha_tmp
fi

if [ -n "${FST_SENHA:-}" ] && [ "${#FST_SENHA}" -lt 12 ]; then
  echo "[AVISO] A senha do servidor tem menos de 12 caracteres (rede local em HTTP puro). Considere uma senha longa."
fi
if [ -n "${FST_DONO_SENHA:-}" ] && [ "${#FST_DONO_SENHA}" -lt 12 ]; then
  echo "[AVISO] A senha de DONO tem menos de 12 caracteres (poderes de moderacao). Considere uma senha longa e diferente da do servidor."
fi
if [ -n "${FST_DONO_SENHA:-}" ] && [ -n "${FST_SENHA:-}" ] \
   && [ "$FST_DONO_SENHA" = "$FST_SENHA" ]; then
  echo "[ERRO] A senha de dono nao pode ser igual a senha do servidor."
  exit 1
fi

echo "Compilando o servidor (na primeira vez demora alguns minutos)..."
if ! cargo build --release --locked; then
  echo "[ERRO] A compilação falhou. Veja as mensagens acima."
  exit 1
fi

./target/release/fst &
pid_servidor=$!
encerrar() {
  trap '' INT TERM HUP
  # Escalada com prazo (pos-2.28.0 item 26, irmao do
  # iniciar-com-link.sh): TERM, 5s, KILL, 2s; wait so se morreu.
  kill "$pid_servidor" 2>/dev/null
  for _ in 1 2 3 4 5; do
    kill -0 "$pid_servidor" 2>/dev/null || break
    sleep 1
  done
  if kill -0 "$pid_servidor" 2>/dev/null; then
    kill -9 "$pid_servidor" 2>/dev/null
    for _ in 1 2; do
      kill -0 "$pid_servidor" 2>/dev/null || break
      sleep 1
    done
  fi
  kill -0 "$pid_servidor" 2>/dev/null || wait "$pid_servidor" 2>/dev/null
  exit 0
}
trap encerrar INT TERM HUP

# So anuncia/abre depois de confirmar que responde (item 64).
saude_ok=0
for _ in $(seq 1 60); do
  if ! kill -0 "$pid_servidor" 2>/dev/null; then
    echo "[ERRO] O servidor fechou ao iniciar (porta $PORTA ocupada?)."
    echo "       Feche o outro programa ou use FST_PORT=3001."
    exit 1
  fi
  if saude_fst "http://127.0.0.1:$PORTA/api/health" 2; then
    saude_ok=1
    break
  fi
  sleep 1
done
if [ "$saude_ok" != "1" ]; then
  echo "[ERRO] O servidor não respondeu em http://127.0.0.1:$PORTA em 60s."
  kill "$pid_servidor" 2>/dev/null
  for _ in 1 2 3 4 5; do
    kill -0 "$pid_servidor" 2>/dev/null || break
    sleep 1
  done
  kill -9 "$pid_servidor" 2>/dev/null
  wait "$pid_servidor" 2>/dev/null
  exit 1
fi

echo "=================================================="
echo "  FST — Discord caseiro v2 (no ar, confirmado)"
echo "  Você:           http://localhost:$PORTA"
[ "$LAN_ABERTA" = "1" ] && echo "  Amigos na rede: http://$LAN_ENDERECO:$PORTA"
echo "  Deixe este terminal aberto. Encerrar: Ctrl+C"
echo "=================================================="
if command -v xdg-open >/dev/null 2>&1; then
  xdg-open "http://localhost:$PORTA" >/dev/null 2>&1 || true
elif command -v open >/dev/null 2>&1; then
  open "http://localhost:$PORTA" >/dev/null 2>&1 || true
fi

wait "$pid_servidor"
codigo=$?
echo "O servidor foi encerrado (codigo $codigo)."
exit "$codigo"
