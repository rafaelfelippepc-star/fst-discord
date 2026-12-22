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
cd "$(dirname "$0")" || exit 1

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

# Le valor do .env decodificando as aspas do env_quote, sem
# "source" (51: .env editado na mao nao executa codigo aqui).
env_get() {
  local linha valor aspas_simples="'" aspas_duplas='"'
  linha="$(grep -E "^$1=" .env | head -n 1 || true)"
  valor="${linha#*=}"
  if [[ "$valor" == "$aspas_simples"*"$aspas_simples" ]]; then
    valor="${valor:1:${#valor}-2}"
  elif [[ "$valor" == "$aspas_duplas"*"$aspas_duplas" ]]; then
    valor="${valor:1:${#valor}-2}"
    valor="${valor//\\\\/$'\x01'}"
    valor="${valor//\\\"/\"}"
    valor="${valor//\\\$/$}"
    valor="${valor//\\t/$'\t'}"
    valor="${valor//\\r/$'\r'}"
    valor="${valor//$'\x01'/\\}"
  fi
  printf '%s' "$valor"
}

# IPv4 de verdade: 4 octetos 0-255, sem zero a esquerda (999.1.1.1
# e 010.0.0.1 nao passam — o coturn anunciaria lixo).
ipv4_valido() {
  local ip="$1" octeto
  [[ "$ip" =~ ^[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}$ ]] || return 1
  local IFS='.'
  # shellcheck disable=SC2206
  local partes=($ip)
  for octeto in "${partes[@]}"; do
    case "$octeto" in 0?*) return 1 ;; esac
    [ "$octeto" -le 255 ] || return 1
  done
  return 0
}

validar_env_existente() {
  local domain senha dono turn ip perm chave repetidas
  # Chave duplicada no .env (pos-2.21.2 item 28): env_get le a
  # PRIMEIRA e o Compose pode ler a ULTIMA — validar um valor e
  # subir com outro (dominio/senha/IP diferentes). Recusa alto,
  # so com o nome da chave (nunca o valor).
  repetidas=""
  for chave in DOMAIN FST_SENHA FST_DONO_SENHA TURN_USER TURN_PASS \
      TURN_EXTERNAL_IP; do
    if [ "$(grep -c "^${chave}=" .env || true)" -gt 1 ]; then
      repetidas="$repetidas $chave"
    fi
  done
  if [ -n "$repetidas" ]; then
    echo "ERRO: .env com chave duplicada:$repetidas."
    echo "Deixe uma linha de cada e rode de novo (o Compose e este"
    echo "script precisam enxergar o mesmo valor)."
    exit 1
  fi
  domain="$(env_get DOMAIN)"
  if [[ ! "$domain" =~ ^[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)+$ ]] || [ "${#domain}" -gt 253 ]; then
    echo "ERRO: DOMAIN do .env invalido. Corrija o .env ou apague-o e rode de novo."
    exit 1
  fi
  senha="$(env_get FST_SENHA)"
  dono="$(env_get FST_DONO_SENHA)"
  if [ -z "$senha" ]; then
    echo "ERRO: FST_SENHA vazia no .env."
    exit 1
  fi
  if [ -n "$dono" ] && [ "$dono" = "$senha" ]; then
    echo "ERRO: a senha de dono do .env e igual a do servidor. Troque uma delas no .env."
    exit 1
  fi
  turn="$(env_get TURN_PASS)"
  if [[ ! "$turn" =~ ^[0-9a-f]{64}$ ]]; then
    echo "ERRO: TURN_PASS do .env nao e o segredo de 64 hex esperado. Apague o .env e rode de novo p/ gerar outro."
    exit 1
  fi
  ip="$(env_get TURN_EXTERNAL_IP)"
  if [ -n "$ip" ] && ! ipv4_valido "$ip"; then
    echo "ERRO: TURN_EXTERNAL_IP do .env nao e um IPv4 valido."
    exit 1
  fi
  perm="$(stat -c '%a' .env 2>/dev/null || echo '')"
  if [ "$perm" != "600" ]; then
    chmod 600 .env
    echo "Permissao do .env ajustada p/ 600."
  fi
}

# coturn.conf (53): segredo fora do comando do container.
gerar_coturn_conf() {
  local turn
  turn="$(env_get TURN_PASS)"
  if [[ ! "$turn" =~ ^[0-9a-f]{64}$ ]]; then
    echo "ERRO: TURN_PASS invalido; coturn.conf nao gerado."
    exit 1
  fi
  umask 077
  local tmp_conf
  tmp_conf="$(mktemp coturn.conf.tmp.XXXXXX)"
  printf 'static-auth-secret=%s\n' "$turn" > "$tmp_conf"
  chmod 600 "$tmp_conf"
  mv "$tmp_conf" coturn.conf
  # Item 10: a imagem coturn roda como nobody (65534). Conf 600 do
  # usuario do host era ILEGIVEL p/ ela: coturn morria/sem segredo
  # e a voz nao conectava, com o instalador anunciando sucesso.
  # Dono nobody + 600: so o coturn le, ninguem mais no host.
  sudo chown 65534:65534 coturn.conf
}

# Versao candidata exata de um pacote (item 30: nada de pacote
# flutuando livre — instala a versao resolvida agora, registrada
# na tela, e um update do repositorio no meio nao mistura conjunto).
versao_candidata() {
  local v
  v="$(apt-cache policy "$1" 2>/dev/null | awk '/Candidate:/ {print $2}')"
  if [ -z "$v" ] || [ "$v" = "(none)" ]; then
    echo "ERRO: pacote $1 sem versao candidata no apt." >&2
    exit 1
  fi
  printf '%s' "$v"
}

# Etapa D (59): nada de "curl | sudo sh" sem pin — Docker vem do
# repositorio APT OFICIAL assinado (chave GPG em keyring proprio,
# apt confere a assinatura de cada pacote). Versao: a estavel do
# repositorio; p/ pinar, rode com DOCKER_VERSION=<versao do
# docker-ce> (ex.: DOCKER_VERSION=5:29.0.0-1~ubuntu.24.04~noble).
if ! command -v docker >/dev/null 2>&1; then
  echo "Instalando Docker (repositorio APT oficial assinado)..."
  sudo apt-get -o Acquire::http::Timeout=30 -o Acquire::https::Timeout=30 -o Acquire::Retries=3 update
  sudo apt-get -o Acquire::http::Timeout=30 -o Acquire::https::Timeout=30 -o Acquire::Retries=3 install -y \
    "ca-certificates=$(versao_candidata ca-certificates)" \
    "curl=$(versao_candidata curl)" \
    "gnupg=$(versao_candidata gnupg)"
  sudo install -m 0755 -d /etc/apt/keyrings
  curl -q -fsSL --connect-timeout 10 --max-time 60 --retry 3 \
    https://download.docker.com/linux/ubuntu/gpg \
    | sudo gpg --dearmor --yes -o /etc/apt/keyrings/docker.gpg
  sudo chmod a+r /etc/apt/keyrings/docker.gpg
  # shellcheck disable=SC1091
  . /etc/os-release
  echo "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/docker.gpg] https://download.docker.com/linux/ubuntu ${VERSION_CODENAME} stable" \
    | sudo tee /etc/apt/sources.list.d/docker.list >/dev/null
  sudo apt-get -o Acquire::http::Timeout=30 -o Acquire::https::Timeout=30 -o Acquire::Retries=3 update
  # Conjunto pinado (30): DOCKER_VERSION manda no ce/cli se dado;
  # containerd/buildx/compose tambem vao em versao exata resolvida
  # (ou CONTAINERD_VERSION/BUILDX_VERSION/COMPOSE_VERSION), nunca
  # flutuando no meio da instalacao.
  versao_ce="${DOCKER_VERSION:-$(versao_candidata docker-ce)}"
  echo "Instalando Docker pinado: docker-ce=$versao_ce"
  sudo apt-get -o Acquire::http::Timeout=30 -o Acquire::https::Timeout=30 -o Acquire::Retries=3 install -y \
    "docker-ce=$versao_ce" "docker-ce-cli=$versao_ce" \
    "containerd.io=${CONTAINERD_VERSION:-$(versao_candidata containerd.io)}" \
    "docker-buildx-plugin=${BUILDX_VERSION:-$(versao_candidata docker-buildx-plugin)}" \
    "docker-compose-plugin=${COMPOSE_VERSION:-$(versao_candidata docker-compose-plugin)}"
  docker --version
fi
if ! sudo docker compose version >/dev/null 2>&1; then
  echo "Instalando o plugin 'docker compose' (repositorio oficial)..."
  sudo apt-get -o Acquire::http::Timeout=30 -o Acquire::https::Timeout=30 -o Acquire::Retries=3 update
  sudo apt-get -o Acquire::http::Timeout=30 -o Acquire::https::Timeout=30 -o Acquire::Retries=3 install -y \
    "docker-compose-plugin=${COMPOSE_VERSION:-$(versao_candidata docker-compose-plugin)}" || true
fi
# Grupo docker (item 28): vale tambem p/ Docker JA instalado (antes
# so quem instalava por aqui entrava no grupo). Sem grupo, todo
# comando manual precisa de sudo. Aviso honesto: grupo docker =
# acesso equivalente a root nesta maquina.
usuario_docker="${SUDO_USER:-$USER}"
if [ "$usuario_docker" != "root" ] && id "$usuario_docker" >/dev/null 2>&1; then
  getent group docker >/dev/null 2>&1 || sudo groupadd docker
  case " $(id -nG "$usuario_docker") " in
    *" docker "*) ;;
    *)
      sudo usermod -aG docker "$usuario_docker"
      echo "Usuario $usuario_docker adicionado ao grupo docker"
      echo "(vale no proximo login; grupo docker equivale a root aqui)."
      ;;
  esac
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
  ip="$(curl -q -fsS --max-time 3 -H 'Authorization: Bearer Oracle' \
    http://169.254.169.254/opc/v2/vnics/ 2>/dev/null \
    | grep -Eo '"publicIp"[^,]*' | grep -Eo '[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+' \
    | head -n 1 || true)"
  if [ -z "$ip" ]; then
    ip="$(curl -q -fsS --max-time 5 https://api.ipify.org 2>/dev/null || true)"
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
  if [ "${#FST_SENHA}" -lt 12 ]; then
    echo "[AVISO] Senha do servidor com menos de 12 caracteres num"
    echo "        endereco publico permanente. Considere uma longa."
  fi
  while true; do
    read_secret "Senha de dono/moderacao (so sua; Enter vazio = sem dono): " vazia-ok
    FST_DONO_SENHA="$REPLY_SECRET"
    if [ -n "$FST_DONO_SENHA" ] && [ "${#FST_DONO_SENHA}" -lt 12 ]; then
      echo "[AVISO] Senha de dono com menos de 12 caracteres (moderacao)."
    fi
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
  while ! ipv4_valido "$TURN_EXTERNAL_IP"; do
    read -rp "IP publico desta maquina (p/ o TURN/voz): " TURN_EXTERNAL_IP
    TURN_EXTERNAL_IP="$(printf '%s' "$TURN_EXTERNAL_IP" | tr -d '[:space:]')"
  done
  echo "IP publico do TURN: $TURN_EXTERNAL_IP"

  umask 077
  tmp_env="$(mktemp .env.tmp.XXXXXX)"
  trap 'rm -f "$tmp_env"' EXIT
  {
    # DOMAIN ja validado (so [a-z0-9.-]) e TURN_PASS e hex: sem aspas.
    printf 'DOMAIN=%s\n' "$DOMAIN"
    printf 'FST_SENHA=%s\n' "$(env_quote "$FST_SENHA")"
    # Sem dono: nao grava a linha (vazia ja vale como sem dono no
    # servidor, mas ausente e mais claro e nao depende disso).
    if [ -n "$FST_DONO_SENHA" ]; then
      printf 'FST_DONO_SENHA=%s\n' "$(env_quote "$FST_DONO_SENHA")"
    fi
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
  # .env ja existe: valida formato/igualdade/permissao (51) sem
  # mostrar valores.
  for chave in DOMAIN FST_SENHA TURN_PASS; do
    if ! grep -Eq "^${chave}=.+" .env; then
      echo "ERRO: .env existente sem $chave. Corrija o .env ou apague-o e rode de novo."
      exit 1
    fi
  done
  validar_env_existente
  if ! grep -Eq '^TURN_EXTERNAL_IP=.+' .env; then
    TURN_EXTERNAL_IP="$(detectar_ip_publico)"
    while ! ipv4_valido "$TURN_EXTERNAL_IP"; do
      read -rp "IP publico desta maquina (p/ o TURN/voz): " TURN_EXTERNAL_IP
      TURN_EXTERNAL_IP="$(printf '%s' "$TURN_EXTERNAL_IP" | tr -d '[:space:]')"
    done
    # Substitui linha vazia/duplicada em vez de anexar outra (o
    # env_get le a primeira e o compose pode ler a ultima: os dois
    # tem que enxergar o mesmo IP). Temporario imprevisivel 600
    # (29): copia do .env com segredos nunca fica legivel p/ todos
    # nem p/ tras se o script morrer no meio.
    umask 077
    tmp_env="$(mktemp .env.tmp.XXXXXX)"
    trap 'rm -f "$tmp_env"' EXIT
    grep -v '^TURN_EXTERNAL_IP=' .env > "$tmp_env" || true
    printf 'TURN_EXTERNAL_IP=%s\n' "$TURN_EXTERNAL_IP" >> "$tmp_env"
    chmod 600 "$tmp_env"
    mv "$tmp_env" .env
    trap - EXIT
    chmod 600 .env
    echo "TURN_EXTERNAL_IP gravado no .env ($TURN_EXTERNAL_IP)."
    unset TURN_EXTERNAL_IP
  fi
  echo "Usando o .env existente (apague-o e rode de novo para reconfigurar)."
fi

# Firewall local (Oracle Ubuntu vem com iptables restritivo),
# IPv4 e IPv6 (51). Persistencia grava SO as regras do FST nos
# arquivos do iptables-persistent, sem salvar regra temporaria
# alheia que esteja ativa agora.
regras_fst=(
  "-p tcp --dport 80" "-p tcp --dport 443" "-p tcp --dport 3478"
  "-p udp --dport 443" "-p udp --dport 3478"
  "-p udp --dport 49152:65535"
)
for regra in "${regras_fst[@]}"; do
  # shellcheck disable=SC2086
  sudo iptables -C INPUT $regra -j ACCEPT 2>/dev/null || sudo iptables -I INPUT $regra -j ACCEPT
  if command -v ip6tables >/dev/null 2>&1; then
    # shellcheck disable=SC2086
    sudo ip6tables -C INPUT $regra -j ACCEPT 2>/dev/null || sudo ip6tables -I INPUT $regra -j ACCEPT || true
  fi
done
if ! command -v netfilter-persistent >/dev/null 2>&1; then
  echo "Instalando iptables-persistent (firewall sobrevive ao reboot)..."
  echo "iptables-persistent iptables-persistent/autosave_v4 boolean false" | sudo debconf-set-selections
  echo "iptables-persistent iptables-persistent/autosave_v6 boolean false" | sudo debconf-set-selections
  sudo DEBIAN_FRONTEND=noninteractive apt-get \
    -o Acquire::http::Timeout=30 -o Acquire::https::Timeout=30 \
    -o Acquire::Retries=3 install -y \
    "iptables-persistent=$(versao_candidata iptables-persistent)"
fi
persistir_regras_fst() {
  local arquivo="$1"
  sudo install -d -m 0755 /etc/iptables
  if ! sudo test -f "$arquivo"; then
    printf '*filter\n:INPUT ACCEPT [0:0]\n:FORWARD ACCEPT [0:0]\n:OUTPUT ACCEPT [0:0]\nCOMMIT\n' \
      | sudo tee "$arquivo" >/dev/null
  fi
  for regra in "${regras_fst[@]}"; do
    local linha="-A INPUT $regra -j ACCEPT"
    if ! sudo grep -qxF "$linha" "$arquivo"; then
      # Insere antes do COMMIT da tabela *filter (nao do primeiro
      # COMMIT do arquivo, que pode fechar outra tabela).
      sudo awk -v linha="$linha" '
        /^\*filter$/ { na_filter=1 }
        na_filter && /^COMMIT$/ && !feito { print linha; feito=1 }
        { print }
        END { if (!feito) { print "*filter"; print ":INPUT ACCEPT [0:0]"; print linha; print "COMMIT" } }
      ' "$arquivo" | sudo tee "$arquivo.tmp-fst" >/dev/null
      sudo mv "$arquivo.tmp-fst" "$arquivo"
    fi
  done
}
persistir_regras_fst /etc/iptables/rules.v4
if command -v ip6tables >/dev/null 2>&1; then
  persistir_regras_fst /etc/iptables/rules.v6
fi

gerar_coturn_conf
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
  if sudo docker compose exec -T fst curl -q -fsS --max-time 3 \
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
# TURN de verdade (item 10): coturn morto = voz de quem esta atras
# de NAT nao conecta. So anuncia sucesso com ele ouvindo em 3478.
echo "Aguardando o TURN (coturn) ouvir em 3478..."
turn_ok=0
for _ in $(seq 1 15); do
  if timeout 3 bash -c 'exec 3<>/dev/tcp/127.0.0.1/3478' 2>/dev/null; then
    turn_ok=1
    break
  fi
  sleep 2
done
if [ "$turn_ok" != "1" ]; then
  echo "ERRO: o coturn nao esta ouvindo em 3478 (voz nao conectaria)."
  echo "Estado e logs:"
  sudo docker compose ps || true
  sudo docker compose logs --tail 50 coturn || true
  exit 1
fi
sudo docker compose ps
DOMAIN="$(env_get DOMAIN)"
# So anuncia HTTPS depois de conferir de FORA (51): health interno
# nao prova DNS/certificado/Security List.
echo "Conferindo o HTTPS de fora (https://$DOMAIN/api/health)..."
https_ok=0
for _ in $(seq 1 15); do
  if curl -q -fsS --max-time 5 "https://$DOMAIN/api/health" >/dev/null 2>&1; then
    https_ok=1
    break
  fi
  sleep 4
done
if [ "$https_ok" != "1" ]; then
  echo "ERRO: o servidor responde por dentro, mas https://$DOMAIN/api/health"
  echo "nao respondeu de fora. Confira: DNS do dominio apontando p/ esta"
  echo "maquina, Security List da Oracle (80/443 tcp, 443 udp) e aguarde o"
  echo "certificado do Caddy. Logs: sudo docker compose logs caddy"
  exit 1
fi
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
