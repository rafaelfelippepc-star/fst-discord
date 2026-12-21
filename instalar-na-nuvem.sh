#!/usr/bin/env bash
# FST na nuvem (Ubuntu, ex.: Oracle Always Free ARM) — instala Docker,
# pede dominio/senhas e sobe servidor + HTTPS automatico + TURN.
#
# Segredos (item 86): senhas sao lidas OCULTAS (read -s, com
# confirmacao), nunca ecoadas no terminal/log, e gravadas no .env com
# quoting seguro para o parser do Docker Compose (caracteres como
# $, #, aspas, barra e espacos nao corrompem o valor). Nunca rode
# este script com "bash -x": isso imprimiria as senhas.
set -euo pipefail
cd "$(dirname "$0")"

# Quoting para o .env do Compose:
# - sem aspas simples no valor: aspas simples = literal no Compose
#   (sem interpolacao de $, sem comentario com #, espacos preservados);
# - com aspas simples no valor: aspas duplas escapando \, ", $ e
#   controles (\t, \r), que o Compose decodifica de volta.
env_quote() {
  local v="$1"
  if [[ "$v" == *"'"* || "$v" == *$'\t'* || "$v" == *$'\r'* ]]; then
    v=${v//\\/\\\\}
    v=${v//\"/\\\"}
    v=${v//\$/\\\$}
    v=${v//$'\t'/\\t}
    v=${v//$'\r'/\\r}
    printf '"%s"' "$v"
  else
    printf "'%s'" "$v"
  fi
}

# Le uma senha oculta duas vezes (confirmacao) e deixa em REPLY_SECRET.
# $1 = rotulo, $2 = "vazia-ok" para permitir vazio (senha de dono).
read_secret() {
  local label="$1" allow_empty="${2:-}" first="" second=""
  while true; do
    IFS= read -rsp "$label" first; echo
    if [ -z "$first" ] && [ "$allow_empty" != "vazia-ok" ]; then
      echo "Senha vazia nao pode. Tente de novo."
      continue
    fi
    if [ -z "$first" ]; then
      REPLY_SECRET=""
      return 0
    fi
    IFS= read -rsp "Repita para confirmar: " second; echo
    if [ "$first" != "$second" ]; then
      echo "As senhas nao batem. Tente de novo."
      continue
    fi
    REPLY_SECRET="$first"
    return 0
  done
}

if ! command -v docker >/dev/null 2>&1; then
  echo "Instalando Docker..."
  curl -fsSL https://get.docker.com | sudo sh
  sudo usermod -aG docker "$USER" || true
fi

if [ ! -f .env ]; then
  echo
  echo "Dominio gratuito: crie um em duckdns.org (ex.: fst.duckdns.org)"
  echo "e aponte para o IP publico desta maquina antes de continuar."
  while true; do
    read -rp "Seu dominio (ex.: fst.duckdns.org): " DOMAIN
    DOMAIN="$(printf '%s' "$DOMAIN" | tr -d '[:space:]' | tr '[:upper:]' '[:lower:]')"
    if [[ "$DOMAIN" =~ ^[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)+$ ]] && [ "${#DOMAIN}" -le 253 ]; then
      break
    fi
    echo "Dominio invalido (use so letras, numeros, hifen e pontos, ex.: fst.duckdns.org)."
  done

  echo "As senhas nao aparecem enquanto voce digita."
  read_secret "Senha do servidor (amigos digitam ao entrar): "
  FST_SENHA="$REPLY_SECRET"
  while true; do
    read_secret "Senha de dono/moderacao (so sua; Enter vazio = sem dono): " vazia-ok
    FST_DONO_SENHA="$REPLY_SECRET"
    if [ -n "$FST_DONO_SENHA" ] && [ "$FST_DONO_SENHA" = "$FST_SENHA" ]; then
      echo "A senha de dono nao pode ser igual a do servidor (quem tem a do servidor viraria dono)."
      continue
    fi
    break
  done
  unset REPLY_SECRET

  # TURN temporario (item 52): este valor vira o segredo HMAC do
  # coturn/FST (FST_TURN_SECRET); cada sessao recebe credencial de
  # 12h derivada dele, o segredo nunca vai para os aparelhos.
  # Forte e unico desta instalacao (32 bytes = 64 hex), nunca
  # mostrado na tela.
  TURN_PASS="$(head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n')"
  if [ "${#TURN_PASS}" -ne 64 ]; then
    echo "ERRO: nao consegui gerar o segredo do TURN. Rode de novo."
    exit 1
  fi

  umask 077
  tmp_env=".env.tmp.$$"
  trap 'rm -f "$tmp_env"' EXIT
  {
    # DOMAIN ja validado (so [a-z0-9.-]) e TURN_PASS e hex: sem aspas.
    printf 'DOMAIN=%s\n' "$DOMAIN"
    printf 'FST_SENHA=%s\n' "$(env_quote "$FST_SENHA")"
    printf 'FST_DONO_SENHA=%s\n' "$(env_quote "$FST_DONO_SENHA")"
    printf 'TURN_USER=fst\n'
    printf 'TURN_PASS=%s\n' "$TURN_PASS"
  } > "$tmp_env"
  chmod 600 "$tmp_env"
  mv "$tmp_env" .env
  trap - EXIT
  chmod 600 .env
  unset FST_SENHA FST_DONO_SENHA TURN_PASS
  echo "Configuracao salva em .env (permissao 600, nao vai para o GitHub)."
else
  # .env ja existe: confere as chaves obrigatorias sem mostrar valores.
  for chave in DOMAIN FST_SENHA TURN_PASS; do
    if ! grep -Eq "^${chave}=.+" .env; then
      echo "ERRO: .env existente sem $chave. Corrija o .env ou apague-o e rode de novo."
      exit 1
    fi
  done
  echo "Usando o .env existente (apague-o e rode de novo para reconfigurar)."
fi

# Firewall local (Oracle Ubuntu vem com iptables restritivo)
for p in 80 443 3478; do
  sudo iptables -C INPUT -p tcp --dport "$p" -j ACCEPT 2>/dev/null || sudo iptables -I INPUT -p tcp --dport "$p" -j ACCEPT
done
sudo iptables -C INPUT -p udp --dport 3478 -j ACCEPT 2>/dev/null || sudo iptables -I INPUT -p udp --dport 3478 -j ACCEPT
sudo iptables -C INPUT -p udp --dport 49152:65535 -j ACCEPT 2>/dev/null || sudo iptables -I INPUT -p udp --dport 49152:65535 -j ACCEPT

echo "Compilando e subindo (primeira vez demora alguns minutos)..."
sudo docker compose up -d --build
DOMAIN="$(grep '^DOMAIN=' .env | head -n 1 | cut -d= -f2- | tr -d "'\"[:space:]")"
echo
echo "=================================================="
echo "  FST no ar: https://$DOMAIN"
echo "  Mande esse link + a senha do servidor aos amigos."
echo "  No app de PC, use esse endereco como servidor."
echo "  Lembre de abrir 80, 443 e 3478 (TCP/UDP) tambem na"
echo "  Security List da Oracle, senao ninguem acessa."
echo "=================================================="
