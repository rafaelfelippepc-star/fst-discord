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

# Etapa D (59): nada de "curl | sudo sh" sem pin — Docker vem do
# repositorio APT OFICIAL assinado (chave GPG em keyring proprio,
# apt confere a assinatura de cada pacote). Versao: a estavel do
# repositorio; p/ pinar, rode com DOCKER_VERSION=<versao do
# docker-ce> (ex.: DOCKER_VERSION=5:29.0.0-1~ubuntu.24.04~noble).
if ! command -v docker >/dev/null 2>&1; then
  echo "Instalando Docker (repositorio APT oficial assinado)..."
  sudo apt-get update
  sudo apt-get install -y ca-certificates curl gnupg
  sudo install -m 0755 -d /etc/apt/keyrings
  curl -fsSL https://download.docker.com/linux/ubuntu/gpg \
    | sudo gpg --dearmor --yes -o /etc/apt/keyrings/docker.gpg
  sudo chmod a+r /etc/apt/keyrings/docker.gpg
  # shellcheck disable=SC1091
  . /etc/os-release
  echo "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/docker.gpg] https://download.docker.com/linux/ubuntu ${VERSION_CODENAME} stable" \
    | sudo tee /etc/apt/sources.list.d/docker.list >/dev/null
  sudo apt-get update
  if [ -n "${DOCKER_VERSION:-}" ]; then
    sudo apt-get install -y \
      "docker-ce=$DOCKER_VERSION" "docker-ce-cli=$DOCKER_VERSION" \
      containerd.io docker-buildx-plugin docker-compose-plugin
  else
    sudo apt-get install -y docker-ce docker-ce-cli containerd.io \
      docker-buildx-plugin docker-compose-plugin
  fi
  sudo usermod -aG docker "$USER" || true
  docker --version
fi
if ! sudo docker compose version >/dev/null 2>&1; then
  echo "ERRO: plugin 'docker compose' nao encontrado. Instale o docker-compose-plugin e rode de novo."
  exit 1
fi

# IP publico p/ o coturn anunciar no relay (Etapa D item 60,
# --external-ip): metadata da Oracle primeiro, servico publico
# depois. Sem IP detectado, pede na mao (nunca sobe anunciando IP
# interno em silencio).
detectar_ip_publico() {
  local ip=""
  ip="$(curl -fsS --max-time 3 -H 'Authorization: Bearer Oracle' \
    http://169.254.169.254/opc/v2/vnics/ 2>/dev/null \
    | grep -Eo '"publicIp"[^,]*' | grep -Eo '[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+' \
    | head -n 1 || true)"
  if [ -z "$ip" ]; then
    ip="$(curl -fsS --max-time 5 https://api.ipify.org 2>/dev/null || true)"
  fi
  printf '%s' "$ip" | tr -d '[:space:]'
}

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

  TURN_EXTERNAL_IP="$(detectar_ip_publico)"
  while ! printf '%s' "$TURN_EXTERNAL_IP" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$'; do
    read -rp "IP publico desta maquina (p/ o TURN/voz): " TURN_EXTERNAL_IP
    TURN_EXTERNAL_IP="$(printf '%s' "$TURN_EXTERNAL_IP" | tr -d '[:space:]')"
  done
  echo "IP publico do TURN: $TURN_EXTERNAL_IP"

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
    printf 'TURN_EXTERNAL_IP=%s\n' "$TURN_EXTERNAL_IP"
  } > "$tmp_env"
  chmod 600 "$tmp_env"
  mv "$tmp_env" .env
  trap - EXIT
  chmod 600 .env
  unset FST_SENHA FST_DONO_SENHA TURN_PASS TURN_EXTERNAL_IP
  echo "Configuracao salva em .env (permissao 600, nao vai para o GitHub)."
else
  # .env ja existe: confere as chaves obrigatorias sem mostrar valores.
  for chave in DOMAIN FST_SENHA TURN_PASS; do
    if ! grep -Eq "^${chave}=.+" .env; then
      echo "ERRO: .env existente sem $chave. Corrija o .env ou apague-o e rode de novo."
      exit 1
    fi
  done
  if ! grep -Eq '^TURN_EXTERNAL_IP=.+' .env; then
    TURN_EXTERNAL_IP="$(detectar_ip_publico)"
    while ! printf '%s' "$TURN_EXTERNAL_IP" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+$'; do
      read -rp "IP publico desta maquina (p/ o TURN/voz): " TURN_EXTERNAL_IP
      TURN_EXTERNAL_IP="$(printf '%s' "$TURN_EXTERNAL_IP" | tr -d '[:space:]')"
    done
    printf 'TURN_EXTERNAL_IP=%s\n' "$TURN_EXTERNAL_IP" >> .env
    chmod 600 .env
    echo "TURN_EXTERNAL_IP gravado no .env ($TURN_EXTERNAL_IP)."
    unset TURN_EXTERNAL_IP
  fi
  echo "Usando o .env existente (apague-o e rode de novo para reconfigurar)."
fi

# Firewall local (Oracle Ubuntu vem com iptables restritivo).
# Etapa D (59): regras PERSISTIDAS (iptables-persistent +
# netfilter-persistent save) — antes sumiam no reboot e o FST
# "parava sozinho" depois de reiniciar a maquina.
for p in 80 443 3478; do
  sudo iptables -C INPUT -p tcp --dport "$p" -j ACCEPT 2>/dev/null || sudo iptables -I INPUT -p tcp --dport "$p" -j ACCEPT
done
sudo iptables -C INPUT -p udp --dport 443 -j ACCEPT 2>/dev/null || sudo iptables -I INPUT -p udp --dport 443 -j ACCEPT
sudo iptables -C INPUT -p udp --dport 3478 -j ACCEPT 2>/dev/null || sudo iptables -I INPUT -p udp --dport 3478 -j ACCEPT
sudo iptables -C INPUT -p udp --dport 49152:65535 -j ACCEPT 2>/dev/null || sudo iptables -I INPUT -p udp --dport 49152:65535 -j ACCEPT
if ! command -v netfilter-persistent >/dev/null 2>&1; then
  echo "Instalando iptables-persistent (firewall sobrevive ao reboot)..."
  echo "iptables-persistent iptables-persistent/autosave_v4 boolean true" | sudo debconf-set-selections
  echo "iptables-persistent iptables-persistent/autosave_v6 boolean true" | sudo debconf-set-selections
  sudo DEBIAN_FRONTEND=noninteractive apt-get install -y iptables-persistent
fi
sudo netfilter-persistent save

echo "Conferindo o docker-compose.yml..."
sudo docker compose config -q
echo "Compilando e subindo (primeira vez demora alguns minutos)..."
sudo docker compose up -d --build

# Healthcheck de verdade (Etapa D item 59): so anuncia "no ar"
# depois que o servidor responde dentro do container; se nao
# responder, mostra o estado/logs e sai com erro.
echo "Aguardando o servidor responder..."
saude_ok=0
for _ in $(seq 1 30); do
  if sudo docker compose exec -T fst curl -fsS --max-time 3 \
       http://127.0.0.1:3000/api/health >/dev/null 2>&1; then
    saude_ok=1
    break
  fi
  sleep 2
done
if [ "$saude_ok" != "1" ]; then
  echo "ERRO: o servidor nao respondeu no healthcheck. Estado e logs:"
  sudo docker compose ps || true
  sudo docker compose logs --tail 50 fst || true
  exit 1
fi
sudo docker compose ps
DOMAIN="$(grep '^DOMAIN=' .env | head -n 1 | cut -d= -f2- | tr -d "'\"[:space:]")"
echo
echo "=================================================="
echo "  FST no ar: https://$DOMAIN"
echo "  Mande esse link + a senha do servidor aos amigos."
echo "  No app de PC, use esse endereco como servidor."
echo "  Lembre de abrir na Security List da Oracle (senao ninguem"
echo "  acessa / a voz nao conecta):"
echo "    80/tcp, 443/tcp, 443/udp (site HTTPS)"
echo "    3478/tcp e 3478/udp (TURN)"
echo "    49152-65535/udp (faixa de relay do TURN — sem ela a voz"
echo "    de quem esta atras de NAT nao conecta)"
echo "=================================================="
