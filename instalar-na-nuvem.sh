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
# Symlink p/ este script (pos-2.29.0 item 30): resolve o
# caminho real antes do cd (ver iniciar.sh) — .env/compose
# sao os da pasta do projeto, nao os da pasta do link.
_fst_script="$0"
while [ -L "$_fst_script" ]; do
  _fst_dir="$(cd "$(dirname "$_fst_script")" && pwd)" || exit 1
  _fst_script="$(readlink "$_fst_script")"
  case "$_fst_script" in /*) ;; *) _fst_script="$_fst_dir/$_fst_script" ;; esac
done
cd "$(dirname "$_fst_script")" || exit 1
unset _fst_script _fst_dir

# Ambiente Docker/Compose herdado neutralizado (item 15): rodando
# como root (sudo transparente) ou com env_keep no sudoers, o
# ambiente de quem chamou chegava inteiro ao `sudo docker
# compose` — COMPOSE_FILE apontava p/ outro compose,
# DOCKER_HOST/DOCKER_CONTEXT p/ outro daemon (com privilegio de
# root!), COMPOSE_PROJECT_NAME/PROFILES/ENV_FILES mudavam o
# projeto, DOCKER_CONFIG trazia credential helper alheio. E as
# variaveis interpoladas no compose (DOMAIN/FST_SENHA/...) vindas
# do shell tem PRECEDENCIA sobre o .env: senha/dominio herdados
# subiam no lugar dos validados aqui. Tudo fora; so os pinos de
# versao do apt (DOCKER_VERSION/COMPOSE_VERSION/...) ficam, que
# sao a entrada documentada deste instalador.
for _fst_var in $(compgen -e); do
  case "$_fst_var" in
    DOCKER_VERSION|COMPOSE_VERSION|CONTAINERD_VERSION|BUILDX_VERSION)
      ;;
    COMPOSE_*|DOCKER_*|BUILDKIT_*)
      unset "$_fst_var" ;;
  esac
done
unset _fst_var
unset DOMAIN FST_SENHA FST_DONO_SENHA FST_PORT TURN_USER \
  TURN_PASS TURN_EXTERNAL_IP

# Rodando como root sem sudo instalado (29): sudo vira funcao
# transparente; sem root e sem sudo, para com explicacao.
if [ "$(id -u)" = "0" ] && ! command -v sudo >/dev/null 2>&1; then
  sudo() { "$@"; }
elif ! command -v sudo >/dev/null 2>&1; then
  echo "ERRO: sudo nao encontrado. Rode como root ou instale o sudo."
  exit 1
fi

# Health de verdade (item 35): corpo do FST, nao qualquer 200.
# --noproxy (32): health/metadata/IP publico nunca vao pelo proxy
# do ambiente (metadata com Authorization vazaria p/ o proxy e o
# ipify devolveria o IP do proxy, nao o desta maquina).
# Args extras de curl depois do timeout (ex.: --resolve).
saude_fst_url() {
  local url="$1" timeout="$2"
  shift 2
  corpo=$(curl -q -fsS --noproxy '*' --max-time "$timeout" "$@" "$url" 2>/dev/null) || return 1
  # Corpo EXATO (pos-2.29.0 item 30), nao substring.
  [ "$(printf '%s' "$corpo" | tr -d '[:space:]')" = '{"status":"ok"}' ]
}

# Comprimento em caracteres, nao bytes de locale (item 30).
comprimento_texto() {
  local n
  n="$(printf '%s' "$1" | LC_ALL=C.UTF-8 wc -m 2>/dev/null | tr -d ' ')"
  case "$n" in ''|*[!0-9]*)
    n="$(printf '%s' "$1" | LC_ALL=en_US.UTF-8 wc -m 2>/dev/null | tr -d ' ')" ;;
  esac
  case "$n" in ''|*[!0-9]*) n="${#1}" ;; esac
  printf '%s' "$n"
}
# Apara SO as bordas (pos-2.29.0 item 30): apagar TODOS os
# espacos transformava "fst .duckdns.org" em outro dominio
# (fst.duckdns.org) e "1.2.3 .4" em outro IP, em silencio.
# Espaco no meio agora e erro de validacao, nao correcao.
aparar_bordas() {
  local v="$1"
  v="${v#"${v%%[![:space:]]*}"}"
  v="${v%"${v##*[![:space:]]}"}"
  printf '%s' "$v"
}

# apt-get unico (32): timeout/retry de rede, espera o lock do
# dpkg (unattended-upgrades de VM nova segurando o lock derrubava
# a instalacao na hora) e nunca pergunta interativo no meio.
apt_get() {
  sudo env DEBIAN_FRONTEND=noninteractive apt-get \
    -o Acquire::http::Timeout=30 -o Acquire::https::Timeout=30 \
    -o Acquire::Retries=3 -o DPkg::Lock::Timeout=300 "$@"
}

lembrete_security_list() {
  echo "Lembre de abrir na Security List da Oracle (senao ninguem"
  echo "acessa / a voz nao conecta): 80/tcp, 443/tcp, 443/udp,"
  echo "3478/tcp, 3478/udp e 49152-65535/udp (relay do TURN)."
}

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
    # So-espacos = vazia (item 26): passava daqui, ia p/ o .env
    # e o servidor recusava a subida no fim da instalacao.
    # Senha com espacos internos/de borda nao e aparada.
    if [ -n "$first" ] && [ -z "${first//[[:space:]]/}" ]; then
      if [ "$allow_empty" = "vazia-ok" ]; then
        echo "Senha so tinha espacos; vale como vazia (sem dono)."
        REPLY_SECRET=""
        return 0
      fi
      echo "Senha so com espacos nao pode. Tente de novo."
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
  # CRLF de editor Windows nao entra no valor (item 43).
  linha="$(grep -E "^$1=" .env | head -n 1 | tr -d '\r' || true)"
  valor="${linha#*=}"
  # Paridade com o parser do Compose (pos-2.29.0 item 30):
  # espacos nas bordas do valor sem aspas nao fazem parte dele;
  # comentario no fim (espaco + #) fora de aspas e comentario,
  # nao valor; depois da aspa de fechamento so pode vir espaco/
  # comentario. Antes env_get devolvia "valor # comentario" e
  # validava um DOMAIN/senha que o Compose nao enxergava.
  valor="$(aparar_bordas "$valor")"
  if [[ "$valor" == "$aspas_simples"* ]]; then
    # Simples: literal ate a proxima aspa simples.
    local resto="${valor:1}"
    valor="${resto%%"$aspas_simples"*}"
  elif [[ "$valor" == "$aspas_duplas"* ]]; then
    # Duplas: ate a aspa nao escapada; decodifica SO os escapes
    # que o env_quote grava (validar_env_existente recusa os
    # outros nas senhas). Placeholder p/ \\ sem colidir com
    # controle cru do valor: usa sequencia improvavel e confere
    # antes — controle cru em aspas duplas ja e recusado nas
    # senhas; nas outras chaves, nao pode virar barra.
    local resto="${valor:1}" i=0 c
    valor=""
    while [ "$i" -lt "${#resto}" ]; do
      c="${resto:i:1}"
      if [ "$c" = '\' ] && [ $((i + 1)) -lt "${#resto}" ]; then
        case "${resto:i+1:1}" in
          '\') valor="$valor"'\' ;;
          '"') valor="$valor\"" ;;
          '$') valor="$valor$" ;;
          t) valor="$valor"$'\t' ;;
          r) valor="$valor"$'\r' ;;
          n) valor="$valor"$'\n' ;;
          *) valor="$valor\\${resto:i+1:1}" ;;
        esac
        i=$((i + 2))
      elif [ "$c" = '"' ]; then
        break
      else
        valor="$valor$c"
        i=$((i + 1))
      fi
    done
  else
    # Sem aspas: comentario " #..." sai; $$ do Compose vira $.
    valor="${valor%%[[:space:]]#*}"
    valor="$(aparar_bordas "$valor")"
    valor="${valor//\$\$/$}"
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

# IP PUBLICO de verdade p/ o coturn anunciar (item 16): privado,
# loopback, CGNAT, link-local, documentacao (TEST-NET), benchmark,
# multicast e reservado anunciavam relay inalcancavel com o
# instalador dizendo sucesso.
ipv4_publico_valido() {
  ipv4_valido "$1" || return 1
  local IFS='.'
  # shellcheck disable=SC2206
  local p=($1)
  case "${p[0]}" in
    0|10|127) return 1 ;;
    100) [ "${p[1]}" -ge 64 ] && [ "${p[1]}" -le 127 ] && return 1 ;;
    169) [ "${p[1]}" = "254" ] && return 1 ;;
    172) [ "${p[1]}" -ge 16 ] && [ "${p[1]}" -le 31 ] && return 1 ;;
    192)
      [ "${p[1]}" = "168" ] && return 1
      [ "${p[1]}" = "0" ] && [ "${p[2]}" = "2" ] && return 1
      ;;
    198)
      { [ "${p[1]}" = "18" ] || [ "${p[1]}" = "19" ]; } && return 1
      [ "${p[1]}" = "51" ] && [ "${p[2]}" = "100" ] && return 1
      ;;
    203) [ "${p[1]}" = "0" ] && [ "${p[2]}" = "113" ] && return 1 ;;
  esac
  [ "${p[0]}" -ge 224 ] && return 1
  return 0
}

# .env editado no Windows (CRLF) ou DOMAIN em maiusculas
# quebrava Caddy/allowed-hosts (item 43): normaliza no lugar,
# temporario 600, antes de validar/subir.
normalizar_env() {
  [ -f .env ] || return 0
  local domain domain_minusculo precisa=0
  domain="$(env_get DOMAIN)"
  domain_minusculo="$(printf '%s' "$domain" | tr '[:upper:]' '[:lower:]')"
  grep -q $'\r' .env && precisa=1
  [ "$domain" != "$domain_minusculo" ] && precisa=1
  [ "$precisa" = "1" ] || return 0
  # mktemp cria 600; umask aqui vazava p/ o resto do script (40)
  local tmp_env
  tmp_env="$(mktemp .env.tmp.XXXXXX)"
  trap 'rm -f "$tmp_env"' EXIT
  if [[ "$domain" =~ ^[A-Za-z0-9.-]+$ ]]; then
    tr -d '\r' < .env | sed "s|^DOMAIN=.*|DOMAIN=$domain_minusculo|" \
      > "$tmp_env"
  else
    tr -d '\r' < .env > "$tmp_env"
  fi
  chmod 600 "$tmp_env"
  mv "$tmp_env" .env
  trap - EXIT
  chmod 600 .env
  echo ".env normalizado (CRLF removido, DOMAIN em minusculas)."
}

validar_env_existente() {
  local domain senha dono turn ip perm chave repetidas
  # Chave duplicada no .env (pos-2.21.2 item 28): env_get le a
  # PRIMEIRA e o Compose pode ler a ULTIMA — validar um valor e
  # subir com outro (dominio/senha/IP diferentes). Recusa alto,
  # so com o nome da chave (nunca o valor).
  repetidas=""
  for chave in DOMAIN FST_SENHA FST_DONO_SENHA FST_PORT TURN_USER \
      TURN_PASS TURN_EXTERNAL_IP; do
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
  # Formato que o Compose aceita mas este parser nao (item 40):
  # "export CHAVE=", "CHAVE = valor" — validar um valor e subir
  # com outro. Recusa pedindo o formato simples CHAVE=valor.
  if grep -Eq '^export[[:space:]]+(DOMAIN|FST_SENHA|FST_DONO_SENHA|FST_PORT|TURN_USER|TURN_PASS|TURN_EXTERNAL_IP)=' .env \
     || grep -Eq '^(DOMAIN|FST_SENHA|FST_DONO_SENHA|FST_PORT|TURN_USER|TURN_PASS|TURN_EXTERNAL_IP)[[:space:]]+=' .env \
     || grep -Eq '^[[:space:]]+[^#[:space:]][^=]*=' .env; then
    echo "ERRO: .env com linha fora do formato CHAVE=valor"
    echo "(sem export, sem espacos ao redor do =). Corrija e rode de novo."
    exit 1
  fi
  domain="$(env_get DOMAIN)"
  if [[ ! "$domain" =~ ^[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)+$ ]] || [ "${#domain}" -gt 253 ]; then
    echo "ERRO: DOMAIN do .env invalido. Corrija o .env ou apague-o e rode de novo."
    exit 1
  fi
  senha="$(env_get FST_SENHA)"
  dono="$(env_get FST_DONO_SENHA)"
  if [ -z "$senha" ] || [ -z "${senha//[[:space:]]/}" ]; then
    echo "ERRO: FST_SENHA vazia/so-espacos no .env."
    exit 1
  fi
  if [ -n "$dono" ] && [ -z "${dono//[[:space:]]/}" ]; then
    echo "ERRO: FST_DONO_SENHA so-espacos no .env (apague a linha"
    echo "p/ ficar sem dono, ou defina uma senha de verdade)."
    exit 1
  fi
  # Placeholder de exemplo nao e senha (item 40).
  case "$(printf '%s' "$senha" | tr '[:upper:]' '[:lower:]')" in
    *troque*|*sua-senha*|*changeme*|*exemplo*|__*__)
      echo "ERRO: FST_SENHA do .env parece placeholder de exemplo."
      echo "Defina uma senha de verdade e rode de novo."
      exit 1
      ;;
  esac
  # $ ou # sem protecao: o Compose interpola/comenta e a senha
  # que sobe nao e a que foi validada aqui (item 40). Aspas
  # SIMPLES bem fechadas = literal. Aspas DUPLAS bem fechadas
  # tambem valem (item 7): e o formato que o proprio env_quote
  # grava quando a senha tem aspa simples/tab/CR, escapando
  # \, ", $ e controles — antes a rodada seguinte recusava o
  # .env que o instalador tinha acabado de escrever (senha com
  # aspa simples + $ ou # nunca mais subia). Em aspas duplas o
  # # e literal, mas $ SEM escape continua interpolando no
  # Compose: recusa. Aspa nao fechada idem (o valor que o
  # Compose le nao e o que o env_get decodifica).
  local chave_senha linha_senha valor_senha resto_senha depois_senha
  for chave_senha in FST_SENHA FST_DONO_SENHA; do
    linha_senha="$(grep -E "^${chave_senha}=" .env | head -n 1 || true)"
    [ -n "$linha_senha" ] || continue
    # Item 22: aspas + comentario no fim e .env VALIDO do Compose
    # ('senha' # nota / "senha" # nota) e era recusado porque a
    # conferencia exigia a linha terminando na aspa. Separa o
    # valor entre aspas do resto: depois da aspa de fechamento
    # so pode vir espaco/comentario (igual ao env_get, que para
    # na aspa). Espacos nas bordas idem (o Compose apara).
    valor_senha="$(aparar_bordas "${linha_senha#*=}")"
    valor_senha="${valor_senha%$'\r'}"
    valor_senha="$(aparar_bordas "$valor_senha")"
    depois_senha=""
    case "$valor_senha" in
      "'"*)
        resto_senha="${valor_senha:1}"
        case "$resto_senha" in
          *"'"*)
            depois_senha="${resto_senha#*"'"}"
            resto_senha="${resto_senha%%"'"*}"
            ;;
          *)
            echo "ERRO: $chave_senha com aspas simples nao fechadas no .env."
            echo "Corrija a linha (ou apague o .env e rode de novo)."
            exit 1
            ;;
        esac
        depois_senha="$(aparar_bordas "$depois_senha")"
        case "$depois_senha" in
          ''|'#'*) ;;
          *)
            echo "ERRO: $chave_senha com texto depois da aspa de"
            echo "fechamento no .env (so comentario pode vir depois)."
            exit 1
            ;;
        esac
        ;;
      '"'*)
        # Acha a aspa de fechamento NAO escapada; o miolo passa
        # pela conferencia de escapes abaixo.
        resto_senha="${valor_senha:1}"
        local i_fecha=0 c_fecha fechou=0
        while [ "$i_fecha" -lt "${#resto_senha}" ]; do
          c_fecha="${resto_senha:i_fecha:1}"
          if [ "$c_fecha" = '\' ]; then
            i_fecha=$((i_fecha + 2))
            continue
          fi
          if [ "$c_fecha" = '"' ]; then
            fechou=1
            break
          fi
          i_fecha=$((i_fecha + 1))
        done
        if [ "$fechou" != "1" ]; then
          echo "ERRO: $chave_senha com aspas duplas nao fechadas no .env."
          echo "Corrija a linha (ou apague o .env e rode de novo)."
          exit 1
        fi
        depois_senha="$(aparar_bordas "${resto_senha:i_fecha+1}")"
        resto_senha="${resto_senha:0:i_fecha}"
        case "$depois_senha" in
          ''|'#'*) ;;
          *)
            echo "ERRO: $chave_senha com texto depois da aspa de"
            echo "fechamento no .env (so comentario pode vir depois)."
            exit 1
            ;;
        esac
        # Duplas (pos-2.28.0 item 28): SO os escapes que o
        # env_quote grava e o env_get decodifica igual ao Compose
        # (\\, \", \$, \t, \r). Escape fora disso (\n, \a, \x41,
        # barra solta no fim) o Compose decodifica de um jeito e
        # este parser de outro: validar uma senha e subir com
        # outra. Recusa o ambiguo em vez de adivinhar. $ sem
        # escape interpolaria; aspa crua fecharia antes.
        local i_senha=0 c_senha prox_senha
        while [ "$i_senha" -lt "${#resto_senha}" ]; do
          c_senha="${resto_senha:i_senha:1}"
          case "$c_senha" in
            '\')
              prox_senha="${resto_senha:i_senha+1:1}"
              case "$prox_senha" in
                '\'|'"'|'$'|'t'|'r') i_senha=$((i_senha + 2)) ;;
                *)
                  echo "ERRO: $chave_senha em aspas duplas com escape"
                  echo "ambiguo no .env: o Compose e este script"
                  echo "decodificariam diferente. Use aspas simples ao"
                  echo "redor da senha (ou apague o .env e rode de novo)."
                  exit 1
                  ;;
              esac
              ;;
            '$'|'"')
              echo "ERRO: $chave_senha em aspas duplas com \$ sem escape"
              echo "(ou aspa solta) no .env: o Compose mudaria o valor."
              echo "Escape o $ com barra invertida (ou apague o .env e rode de novo)."
              exit 1
              ;;
            *)
              if [[ "$c_senha" < " " ]]; then
                echo "ERRO: $chave_senha com caractere de controle cru"
                echo "no .env. Use aspas simples (ou apague o .env e rode de novo)."
                exit 1
              fi
              i_senha=$((i_senha + 1))
              ;;
          esac
        done
        ;;
      *)
        # Sem aspas: comentario " #..." no fim sai (o Compose le
        # so o valor; item 22) e # colado no valor e valor, nao
        # comentario. $ continua recusado (interpolacao) e aspa
        # solta idem (fecha/abre onde o env_get nao ve).
        resto_senha="$(aparar_bordas "${valor_senha%%[[:space:]]#*}")"
        case "$resto_senha" in
          *'$'*|*"'"*|*'"'*)
            echo "ERRO: $chave_senha com \$ ou aspa sem protecao no"
            echo ".env: o Compose mudaria o valor. Use aspas simples"
            echo "ao redor da senha (ou apague o .env e rode de novo)."
            exit 1
            ;;
        esac
        ;;
    esac
  done
  if [ -n "$dono" ] && [ "$dono" = "$senha" ]; then
    echo "ERRO: a senha de dono do .env e igual a do servidor. Troque uma delas no .env."
    exit 1
  fi
  # Senha curta ja gravada (32): avisa sem bloquear a instalacao
  # existente, igual a leitura nova.
  if [ "$(comprimento_texto "$senha")" -lt 12 ]; then
    echo "[AVISO] FST_SENHA do .env tem menos de 12 caracteres num endereco publico permanente. Considere trocar por uma longa."
  fi
  if [ -n "$dono" ] && [ "$(comprimento_texto "$dono")" -lt 12 ]; then
    echo "[AVISO] FST_DONO_SENHA do .env tem menos de 12 caracteres (moderacao)."
  fi
  turn="$(env_get TURN_PASS)"
  if [[ ! "$turn" =~ ^[0-9a-f]{64}$ ]]; then
    echo "ERRO: TURN_PASS do .env nao e o segredo de 64 hex esperado. Apague o .env e rode de novo p/ gerar outro."
    exit 1
  fi
  ip="$(env_get TURN_EXTERNAL_IP)"
  if [ -n "$ip" ] && ! ipv4_publico_valido "$ip"; then
    echo "ERRO: TURN_EXTERNAL_IP do .env nao e um IPv4 PUBLICO valido"
    echo "(privado/loopback/CGNAT/documentacao nao serve p/ o relay)."
    exit 1
  fi
  # FST_PORT opcional (padrao 3000 no compose/Caddy/healthcheck):
  # lixo aqui subia servidor numa porta e proxy/health em outra.
  local porta_env
  porta_env="$(env_get FST_PORT)"
  if [ -n "$porta_env" ]; then
    case "$porta_env" in
      *[!0-9]*)
        echo "ERRO: FST_PORT do .env nao e um numero de porta valido."
        exit 1
        ;;
    esac
    # 03000 = 3000 (item 22): zero a esquerda e valido p/ o
    # servidor/Caddy/curl e era recusado aqui. Tira os zeros
    # antes da faixa (00000 cai no <1 abaixo).
    while [ "${#porta_env}" -gt 1 ] && [ "${porta_env#0}" != "$porta_env" ]; do
      porta_env="${porta_env#0}"
    done
    if [ "${#porta_env}" -gt 5 ] || [ "$porta_env" -lt 1 ] || [ "$porta_env" -gt 65535 ]; then
      echo "ERRO: FST_PORT do .env fora da faixa 1-65535."
      exit 1
    fi
  fi
  perm="$(stat -c '%a' .env 2>/dev/null || echo '')"
  if [ "$perm" != "600" ]; then
    chmod 600 .env
    echo "Permissao do .env ajustada p/ 600."
  fi
}

# coturn.conf (53): segredo fora do comando do container.
gerar_coturn_conf() {
  # Temporario de rodada morta no meio (item 25): coturn.conf.tmp.*
  # e .env.tmp.* carregam segredo; velho (>1h, nao e de rodada
  # concorrente viva) sai antes de gerar outro.
  find . -maxdepth 1 \( -name 'coturn.conf.tmp.*' -o -name '.env.tmp.*' \) \
    -mmin +60 -exec rm -f {} + 2>/dev/null || true
  local turn
  turn="$(env_get TURN_PASS)"
  if [[ ! "$turn" =~ ^[0-9a-f]{64}$ ]]; then
    echo "ERRO: TURN_PASS invalido; coturn.conf nao gerado."
    exit 1
  fi
  # mktemp cria 600; umask aqui vazava p/ o resto do script (40)
  local tmp_conf
  tmp_conf="$(mktemp coturn.conf.tmp.XXXXXX)"
  printf 'static-auth-secret=%s\n' "$turn" > "$tmp_conf"
  chmod 600 "$tmp_conf"
  mv "$tmp_conf" coturn.conf
  # Item 10: a imagem coturn roda como nobody (65534). Conf 600 do
  # usuario do host era ILEGIVEL p/ ela: coturn morria/sem segredo
  # e a voz nao conectava, com o instalador anunciando sucesso.
  # Dono nobody + 600: so o coturn le, ninguem mais no host.
  if ! sudo chown 65534:65534 coturn.conf; then
    echo "ERRO: nao consegui dar o coturn.conf p/ o usuario do coturn"
    echo "(65534:65534). Sem isso ele nao le o segredo e a voz morre."
    exit 1
  fi
  # Confere dono+permissao de verdade (nao so o chown sem erro):
  # 600 de outro dono = coturn sem segredo e voz morta em silencio.
  if [ "$(sudo stat -c '%u:%g %a' coturn.conf 2>/dev/null)" != "65534:65534 600" ]; then
    echo "ERRO: coturn.conf nao ficou 65534:65534 com permissao 600."
    echo "Sem isso o coturn nao le o segredo e a voz morre."
    exit 1
  fi
  # Formato conferido (pos-2.28.0 item 30): uma linha so,
  # static-auth-secret=<64 hex> igual ao TURN_PASS do .env.
  # Comparacao no shell (item 26): o grep com o segredo no
  # argumento aparecia no ps de qualquer usuario da maquina.
  # sudo cat nao leva segredo no argv; o valor vive so na
  # variavel deste processo.
  local conteudo_conf
  conteudo_conf="$(sudo cat coturn.conf 2>/dev/null || true)"
  if [ "$conteudo_conf" != "static-auth-secret=$turn" ]; then
    echo "ERRO: coturn.conf gerado nao confere o formato esperado"
    echo "(static-auth-secret do TURN_PASS). Voz nao subiria certa."
    exit 1
  fi
}

# Versao candidata exata de um pacote (item 30: nada de pacote
# flutuando livre — instala a versao resolvida agora, registrada
# na tela, e um update do repositorio no meio nao mistura conjunto).
versao_candidata() {
  local v
  # LC_ALL=C (32): em Ubuntu pt-BR o rotulo vira "Candidato:" e
  # o awk nao achava versao nenhuma.
  v="$(LC_ALL=C apt-cache policy "$1" 2>/dev/null | awk '/Candidate:/ {print $2}')"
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
  # So Ubuntu recebe o repo Ubuntu (29): Debian/outro com codename
  # daqui quebra o apt. Arquitetura: amd64/arm64 (Oracle ARM).
  # shellcheck disable=SC1091
  . /etc/os-release
  if [ "${ID:-}" != "ubuntu" ]; then
    echo "ERRO: este instalador automatico e p/ Ubuntu (detectado: ${ID:-desconhecido})."
    echo "Instale o Docker + plugin compose pela documentacao da sua"
    echo "distribuicao e rode de novo: com o Docker presente, o resto segue."
    exit 1
  fi
  case "$(dpkg --print-architecture)" in
    amd64|arm64) ;;
    *)
      echo "ERRO: arquitetura $(dpkg --print-architecture) sem Docker oficial aqui (amd64/arm64)."
      exit 1
      ;;
  esac
  echo "Instalando Docker (repositorio APT oficial assinado)..."
  apt_get update
  apt_get install -y \
    "ca-certificates=$(versao_candidata ca-certificates)" \
    "curl=$(versao_candidata curl)" \
    "gnupg=$(versao_candidata gnupg)"
  sudo install -m 0755 -d /etc/apt/keyrings
  # Chave GPG baixada por HTTPS do dominio oficial E conferida
  # contra o fingerprint pinado (pos-2.28.0 item 35): TOFU puro
  # aceitava qualquer chave que o caminho de rede entregasse na
  # primeira instalacao, e depois o apt confiava nela p/ sempre.
  # Fingerprint oficial da chave "Docker Release (CE deb)":
  # 9DC8 5822 9FC7 DD38 854A E2D8 8D81 803C 0EBF CD88.
  # Divergiu (rede adulterada ou Docker trocou a chave) = PARA
  # sem instalar chave/repo nenhum; atualizar o pin e decisao
  # consciente de quem mantem o script, nao aceite automatico.
  DOCKER_GPG_FINGERPRINT="9DC858229FC7DD38854AE2D88D81803C0EBFCD88"
  chave_tmp="$(mktemp)"
  if ! curl -q -fsSL --connect-timeout 10 --max-time 60 --retry 3 \
      https://download.docker.com/linux/ubuntu/gpg -o "$chave_tmp"; then
    rm -f "$chave_tmp"
    echo "ERRO: nao consegui baixar a chave GPG do Docker."
    exit 1
  fi
  # Uma chave primaria so, fingerprint exato (fpr do pub; subchave
  # tem fpr proprio e nao conta).
  fingerprint_lido="$(gpg --batch --show-keys --with-colons \
    --with-fingerprint "$chave_tmp" 2>/dev/null \
    | awk -F: '$1 == "pub" { pubs++ } $1 == "fpr" && !fpr { fpr = $10 }
               END { if (pubs == 1) print fpr }')"
  if [ "$fingerprint_lido" != "$DOCKER_GPG_FINGERPRINT" ]; then
    rm -f "$chave_tmp"
    echo "ERRO: a chave GPG baixada nao confere o fingerprint"
    echo "oficial do Docker (esperado $DOCKER_GPG_FINGERPRINT,"
    echo "veio ${fingerprint_lido:-ilegivel}). Nao instalei chave"
    echo "nem repositorio nenhum. Confira a rede e, se o Docker"
    echo "trocou a chave, atualize o pin neste script de proposito."
    exit 1
  fi
  sudo gpg --dearmor --yes -o /etc/apt/keyrings/docker.gpg < "$chave_tmp"
  rm -f "$chave_tmp"
  sudo chmod a+r /etc/apt/keyrings/docker.gpg
  # shellcheck disable=SC1091
  . /etc/os-release
  echo "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/docker.gpg] https://download.docker.com/linux/ubuntu ${VERSION_CODENAME} stable" \
    | sudo tee /etc/apt/sources.list.d/docker.list >/dev/null
  apt_get update
  # Conjunto pinado (30): DOCKER_VERSION manda no ce/cli se dado;
  # containerd/buildx/compose tambem vao em versao exata resolvida
  # (ou CONTAINERD_VERSION/BUILDX_VERSION/COMPOSE_VERSION), nunca
  # flutuando no meio da instalacao.
  versao_ce="${DOCKER_VERSION:-$(versao_candidata docker-ce)}"
  echo "Instalando Docker pinado: docker-ce=$versao_ce"
  apt_get install -y \
    "docker-ce=$versao_ce" "docker-ce-cli=$versao_ce" \
    "containerd.io=${CONTAINERD_VERSION:-$(versao_candidata containerd.io)}" \
    "docker-buildx-plugin=${BUILDX_VERSION:-$(versao_candidata docker-buildx-plugin)}" \
    "docker-compose-plugin=${COMPOSE_VERSION:-$(versao_candidata docker-compose-plugin)}"
  docker --version
fi
# Docker presente mas daemon parado/desabilitado (29): tenta subir
# pelo systemd antes de qualquer compose; sem daemon, erro claro.
if ! sudo docker info >/dev/null 2>&1; then
  echo "Docker instalado mas daemon nao responde; tentando iniciar..."
  if command -v systemctl >/dev/null 2>&1; then
    sudo systemctl enable --now docker || true
  fi
  for _ in 1 2 3 4 5; do
    sudo docker info >/dev/null 2>&1 && break
    sleep 2
  done
  if ! sudo docker info >/dev/null 2>&1; then
    echo "ERRO: daemon do Docker nao subiu. Veja: sudo systemctl status docker"
    exit 1
  fi
fi
if ! sudo docker compose version >/dev/null 2>&1; then
  echo "Instalando o plugin 'docker compose' (repositorio oficial)..."
  apt_get update
  # Sem mascara (29): se o repo do Docker nao esta configurado
  # (Docker veio de outra origem), o pacote nao existe no apt e o
  # erro tem que dizer isso, nao virar compose ausente generico.
  if ! grep -q 'Candidate: [0-9]' <<<"$(LC_ALL=C apt-cache policy docker-compose-plugin 2>/dev/null)"; then
    echo "ERRO: pacote docker-compose-plugin sem candidato no apt."
    echo "O repositorio oficial do Docker nao parece configurado nesta"
    echo "maquina. Configure-o (download.docker.com) ou instale o"
    echo "plugin compose v2 e rode de novo."
    exit 1
  fi
  apt_get install -y \
    "docker-compose-plugin=${COMPOSE_VERSION:-$(versao_candidata docker-compose-plugin)}"
fi
# Grupo docker (item 28): vale tambem p/ Docker JA instalado (antes
# so quem instalava por aqui entrava no grupo). Sem grupo, todo
# comando manual precisa de sudo. Aviso honesto: grupo docker =
# acesso equivalente a root nesta maquina.
# Quem recebe o grupo: o usuario REAL que chamou (item 29).
# SUDO_USER herdado de outra sessao/automacao direcionava a
# concessao (grupo docker = root) p/ outra pessoa, inclusive
# fora de TTY com FST_GRUPO_DOCKER=sim. SUDO_USER so vale com
# prova de sudo de verdade: processo root + SUDO_UID numerico
# batendo com o UID daquele usuario. Sem isso, vale quem esta
# rodando (id -un, nao o $USER editavel do ambiente); root sem
# sudo provado nao concede p/ ninguem.
usuario_docker="$(id -un)"
if [ "$(id -u)" = "0" ] && [ -n "${SUDO_USER:-}" ] \
   && [ "$SUDO_USER" != "root" ] \
   && case "${SUDO_UID:-}" in ''|*[!0-9]*) false;; *) true;; esac \
   && [ "$(id -u "$SUDO_USER" 2>/dev/null || echo -1)" = "$SUDO_UID" ]; then
  usuario_docker="$SUDO_USER"
fi
if [ "$usuario_docker" != "root" ] && id "$usuario_docker" >/dev/null 2>&1; then
  getent group docker >/dev/null 2>&1 || sudo groupadd docker
  case " $(id -nG "$usuario_docker") " in
    *" docker "*) ;;
    *)
      echo "O usuario $usuario_docker ainda nao esta no grupo docker."
      echo "Grupo docker equivale a ROOT nesta maquina (quem entra"
      echo "controla containers e, com isso, o host)."
      if [ -t 0 ]; then
        read -rp "Adicionar $usuario_docker ao grupo docker? [s/N] " confirma_grupo
        case "$confirma_grupo" in
          s|S|sim|SIM) ;;
          *)
            echo "Sem grupo: comandos manuais do docker vao pedir sudo. Seguindo."
            confirma_grupo=""
            ;;
        esac
      elif [ "${FST_GRUPO_DOCKER:-}" = "sim" ]; then
        # Opt-in explicito p/ automacao (item 12).
        confirma_grupo="s"
      else
        # Item 12: fora de TTY NUNCA concede grupo docker (=
        # root) sem perguntar. Automacao que quer: FST_GRUPO_DOCKER=sim.
        echo "Sem terminal p/ perguntar: NAO adicionei ao grupo docker."
        echo "Comandos manuais vao pedir sudo. P/ conceder mesmo assim,"
        echo "rode com FST_GRUPO_DOCKER=sim (grupo docker equivale a root)."
        confirma_grupo=""
      fi
      if [ -n "${confirma_grupo:-}" ]; then
      sudo usermod -aG docker "$usuario_docker"
      echo "Usuario $usuario_docker adicionado ao grupo docker"
      echo "(vale no proximo login; grupo docker equivale a root aqui)."
      fi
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
# IP da metadata da nuvem = PROVA: e o publicIp da VNIC desta
# maquina, endereco de entrada de verdade do relay.
detectar_ip_metadata() {
  local ip=""
  ip="$(curl -q -fsS --noproxy '*' --max-time 3 -H 'Authorization: Bearer Oracle' \
    http://169.254.169.254/opc/v2/vnics/ 2>/dev/null \
    | grep -Eo '"publicIp"[^,]*' | grep -Eo '[0-9]+\.[0-9]+\.[0-9]+\.[0-9]+' \
    | head -n 1 || true)"
  # Metadata pode devolver IP PRIVADO (VNIC sem publico, outra
  # nuvem imitando o endpoint): privado nao serve de external-ip.
  if ipv4_publico_valido "$ip"; then
    printf '%s' "$ip" | tr -d '[:space:]'
  fi
}
# IP de SAIDA (ipify) NAO e prova (item 24): atras de VPN/NAT/
# proxy ele e o endereco de saida, nao o de entrada do relay —
# trocar o TURN_EXTERNAL_IP por ele anunciava relay errado e
# a voz de fora morria com o instalador dizendo sucesso. So
# vira configuracao com confirmacao de quem instalou.
detectar_ip_saida() {
  local ip=""
  # -4 forcado (29): sem ele, maquina dual-stack pode devolver
  # IPv6 e o TURN anunciaria endereco que o relay nao usa.
  ip="$(curl -q -4 -fsS --noproxy '*' --max-time 5 https://api.ipify.org 2>/dev/null || true)"
  if ipv4_publico_valido "$ip"; then
    printf '%s' "$ip" | tr -d '[:space:]'
  fi
}
# Escolha inicial do TURN_EXTERNAL_IP (sem configurado ainda):
# metadata usa direto; saida so com confirmacao; senao, manual.
escolher_turn_external_ip() {
  TURN_EXTERNAL_IP="$(detectar_ip_metadata)"
  if [ -n "$TURN_EXTERNAL_IP" ]; then
    echo "IP publico do TURN (metadata da nuvem): $TURN_EXTERNAL_IP"
    return 0
  fi
  local ip_saida confirma_ip=""
  ip_saida="$(detectar_ip_saida)"
  if [ -n "$ip_saida" ]; then
    echo "[AVISO] IP de saida detectado: $ip_saida"
    echo "        Ele pode ser de VPN/NAT/proxy, nao o endereco"
    echo "        de entrada desta maquina (relay anunciaria errado)."
    if [ -t 0 ]; then
      read -rp "Usar $ip_saida como IP publico do TURN? [s/N] " confirma_ip
      case "$confirma_ip" in
        s|S|sim|SIM) TURN_EXTERNAL_IP="$ip_saida" ;;
      esac
    else
      echo "ERRO: sem metadata da nuvem e sem terminal p/ confirmar"
      echo "o IP de saida ($ip_saida). Rode interativo ou defina"
      echo "TURN_EXTERNAL_IP no .env com o IP publico de entrada."
      exit 1
    fi
  fi
  while ! ipv4_publico_valido "$TURN_EXTERNAL_IP"; do
    read -rp "IP publico desta maquina (p/ o TURN/voz): " TURN_EXTERNAL_IP
    TURN_EXTERNAL_IP="$(aparar_bordas "$TURN_EXTERNAL_IP")"
  done
  echo "IP publico do TURN: $TURN_EXTERNAL_IP"
}

# Grava TURN_EXTERNAL_IP no .env substituindo a linha (nunca
# anexa outra: env_get le a primeira e o Compose pode ler a
# ultima). Temporario imprevisivel 600, igual ao resto.
gravar_turn_external_ip() {
  local tmp_env
  tmp_env="$(mktemp .env.tmp.XXXXXX)"
  trap 'rm -f "$tmp_env"' EXIT
  grep -v '^TURN_EXTERNAL_IP=' .env > "$tmp_env" || true
  printf 'TURN_EXTERNAL_IP=%s\n' "$1" >> "$tmp_env"
  chmod 600 "$tmp_env"
  mv "$tmp_env" .env
  trap - EXIT
  chmod 600 .env
}
# IP reconferido a cada rodada (pos-2.30.1 item 7): VM recriada/
# IP publico trocado deixava o TURN_EXTERNAL_IP velho no .env p/
# sempre e o relay anunciava IP morto com o instalador dizendo
# sucesso. Detectou IP publico diferente = atualiza o .env (o
# comando do coturn muda e o compose recria; a conferencia do
# container abaixo prova). Nao conseguiu detectar = mantem o
# gravado, avisa e NAO conta como sucesso provado no fim
# (IP_NAO_CONFERIDO), sem apagar um IP que pode estar certo.
IP_NAO_CONFERIDO=0
reconferir_turn_external_ip() {
  local ip_gravado ip_metadata ip_saida confirma_ip=""
  ip_gravado="$(env_get TURN_EXTERNAL_IP)"
  ip_metadata="$(detectar_ip_metadata)"
  if [ -n "$ip_metadata" ]; then
    # Prova da nuvem: trocou de verdade, atualiza (item 7).
    if [ "$ip_metadata" != "$ip_gravado" ]; then
      echo "[AVISO] O IP publico desta maquina mudou"
      echo "        ($ip_gravado -> $ip_metadata, metadata da nuvem):"
      echo "        atualizando o TURN_EXTERNAL_IP do .env; o"
      echo "        coturn sera recriado p/ anunciar o IP novo."
      gravar_turn_external_ip "$ip_metadata"
    else
      echo "IP publico do TURN reconferido: $ip_metadata (sem mudanca)."
    fi
    return 0
  fi
  ip_saida="$(detectar_ip_saida)"
  if [ -n "$ip_saida" ] && [ "$ip_saida" = "$ip_gravado" ]; then
    echo "IP publico do TURN reconferido: $ip_saida (sem mudanca)."
    return 0
  fi
  if [ -n "$ip_saida" ]; then
    # Saida diferente NAO troca sozinha (item 24): VPN/NAT faz
    # a saida ser outro endereco e o relay passaria a anunciar
    # IP que nao recebe nada. Mantem o configurado; so troca
    # com confirmacao no terminal.
    echo "[AVISO] O IP de SAIDA detectado ($ip_saida) difere do"
    echo "        TURN_EXTERNAL_IP configurado ($ip_gravado)."
    echo "        Saida pode ser VPN/NAT/proxy: NAO troquei sozinho."
    if [ -t 0 ]; then
      read -rp "Trocar o IP do TURN p/ $ip_saida? [s/N] " confirma_ip
      case "$confirma_ip" in
        s|S|sim|SIM)
          gravar_turn_external_ip "$ip_saida"
          echo "TURN_EXTERNAL_IP atualizado p/ $ip_saida (confirmado)."
          return 0
          ;;
      esac
    fi
    IP_NAO_CONFERIDO=1
    echo "        Mantendo $ip_gravado. Se o IP de entrada mudou"
    echo "        de verdade, confirme na proxima rodada ou edite"
    echo "        o TURN_EXTERNAL_IP no .env."
    return 0
  fi
  IP_NAO_CONFERIDO=1
  echo "[AVISO] Nao consegui reconferir o IP publico agora"
  echo "        (metadata/servico de IP nao responderam):"
  echo "        mantendo TURN_EXTERNAL_IP=$ip_gravado do .env."
  echo "        Se esse IP estiver velho, o relay anuncia um"
  echo "        endereco morto e a voz de fora nao conecta;"
  echo "        rode de novo com a rede de pe p/ reconferir."
}

if [ ! -f .env ]; then
  echo
  echo "Dominio gratuito: crie um em duckdns.org (ex.: fst.duckdns.org)"
  echo "e aponte para o IP publico desta maquina antes de continuar."
  while true; do
    read -rp "Seu dominio (ex.: fst.duckdns.org): " DOMAIN
    DOMAIN="$(aparar_bordas "$DOMAIN" | tr '[:upper:]' '[:lower:]')"
    if [[ "$DOMAIN" =~ ^[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)+$ ]] && [ "${#DOMAIN}" -le 253 ]; then
      break
    fi
    echo "Dominio invalido (use so letras, numeros, hifen e pontos, ex.: fst.duckdns.org)."
  done

  echo "As senhas nao aparecem enquanto voce digita."
  read_secret "Senha do servidor (amigos digitam ao entrar): "
  FST_SENHA="$REPLY_SECRET"
  if [ "$(comprimento_texto "$FST_SENHA")" -lt 12 ]; then
    echo "[AVISO] Senha do servidor com menos de 12 caracteres num"
    echo "        endereco publico permanente. Considere uma longa."
  fi
  while true; do
    read_secret "Senha de dono/moderacao (so sua; Enter vazio = sem dono): " vazia-ok
    FST_DONO_SENHA="$REPLY_SECRET"
    if [ -n "$FST_DONO_SENHA" ] && [ "$(comprimento_texto "$FST_DONO_SENHA")" -lt 12 ]; then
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

  escolher_turn_external_ip

  # mktemp cria 600; umask aqui vazava p/ o resto do script (40)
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
  normalizar_env
  validar_env_existente
  if ! grep -Eq '^TURN_EXTERNAL_IP=.+' .env; then
    escolher_turn_external_ip
    gravar_turn_external_ip "$TURN_EXTERNAL_IP"
    echo "TURN_EXTERNAL_IP gravado no .env ($TURN_EXTERNAL_IP)."
    unset TURN_EXTERNAL_IP
  fi
  # Mesmo com IP ja gravado: reconfere o atual (item 7).
  reconferir_turn_external_ip
  echo "Usando o .env existente (apague-o e rode de novo para reconfigurar)."
fi

# Firewall local (Oracle Ubuntu vem com iptables restritivo),
# IPv4 e IPv6 (51). Persistencia grava SO as regras do FST nos
# arquivos do iptables-persistent, sem salvar regra temporaria
# alheia que esteja ativa agora.
# ATENCAO (item 16): regra INPUT governa o coturn (network host)
# e servico local, mas NAO as portas publicadas pelo Docker
# (80/443 do Caddy): elas entram por DNAT e passam por
# FORWARD/DOCKER-USER, nao por INPUT. Ou seja: INPUT aberta nao
# e o que libera o site, e fechar INPUT nao fecha o Caddy.
# Quem manda no caminho de fora e a Security List da nuvem +
# DOCKER-USER/FORWARD desta maquina. Se voce restringiu
# DOCKER-USER/FORWARD na mao, libere 80/443 tcp e 443 udp la;
# este script nao mexe nessas chains (o Docker as recria).
# INPUT so p/ o coturn (network host): 3478 tcp/udp + relay
# udp. 80/443 tcp e 443 udp sao do Caddy via Docker (DNAT ->
# FORWARD/DOCKER-USER, nunca INPUT): abrir INPUT p/ elas nao
# liberava o site e ainda expunha qualquer servico local que
# um dia escutasse nessas portas no host (item 23).
regras_fst=(
  "-p tcp --dport 3478"
  "-p udp --dport 3478"
  "-p udp --dport 49152:65535"
)
# Regras que versoes antigas abriam em INPUT sem necessidade:
# removidas ao vivo e do persistido (sao as linhas exatas que
# este instalador gravava; o Caddy segue pelo Docker).
regras_remover=(
  "-p tcp --dport 80" "-p tcp --dport 443" "-p udp --dport 443"
)
for regra in "${regras_remover[@]}"; do
  # shellcheck disable=SC2086
  while sudo iptables -C INPUT $regra -j ACCEPT 2>/dev/null; do
    # shellcheck disable=SC2086
    sudo iptables -D INPUT $regra -j ACCEPT 2>/dev/null || break
  done
  if command -v ip6tables >/dev/null 2>&1; then
    # shellcheck disable=SC2086
    while sudo ip6tables -C INPUT $regra -j ACCEPT 2>/dev/null; do
      # shellcheck disable=SC2086
      sudo ip6tables -D INPUT $regra -j ACCEPT 2>/dev/null || break
    done
  fi
done
for regra in "${regras_fst[@]}"; do
  # shellcheck disable=SC2086
  sudo iptables -C INPUT $regra -j ACCEPT 2>/dev/null || sudo iptables -I INPUT $regra -j ACCEPT
  if command -v ip6tables >/dev/null 2>&1; then
    # IPv6 ativo e ip6tables falhando NAO e ignorado (29): regra
    # v6 ausente = site/voz mortos p/ quem chega por IPv6.
    # shellcheck disable=SC2086
    if ! sudo ip6tables -C INPUT $regra -j ACCEPT 2>/dev/null; then
      # shellcheck disable=SC2086
      if ! sudo ip6tables -I INPUT $regra -j ACCEPT 2>/dev/null; then
        if [ -s /proc/net/if_inet6 ]; then
          echo "ERRO: ip6tables falhou com IPv6 ativo (regra: $regra)."
          echo "Confira o firewall IPv6 e rode de novo."
          exit 1
        fi
        echo "[AVISO] ip6tables nao aplicou ($regra); IPv6 parece desligado aqui."
      fi
    fi
  fi
done
if ! command -v netfilter-persistent >/dev/null 2>&1; then
  echo "Instalando iptables-persistent (firewall sobrevive ao reboot)..."
  echo "iptables-persistent iptables-persistent/autosave_v4 boolean false" | sudo debconf-set-selections
  echo "iptables-persistent iptables-persistent/autosave_v6 boolean false" | sudo debconf-set-selections
  apt_get update
  apt_get install -y \
    "iptables-persistent=$(versao_candidata iptables-persistent)"
fi
# Habilita no boot SEMPRE (item 16): ja instalado mas desabilitado
# perdia as regras no reboot do mesmo jeito.
if command -v netfilter-persistent >/dev/null 2>&1 \
   && command -v systemctl >/dev/null 2>&1; then
  sudo systemctl enable netfilter-persistent >/dev/null 2>&1 \
    || echo "[AVISO] nao consegui habilitar o netfilter-persistent no boot; confira com: systemctl status netfilter-persistent"
fi
# FORWARD/DOCKER-USER restritivo detectado = aviso (item 16).
if sudo iptables -S FORWARD 2>/dev/null | head -n 1 | grep -q 'DROP'; then
  echo "[AVISO] Politica FORWARD e DROP nesta maquina: as portas"
  echo "        publicadas pelo Docker (80/443) passam por"
  echo "        FORWARD/DOCKER-USER, nao por INPUT. Se o site nao"
  echo "        abrir de fora, libere 80/443 tcp e 443 udp em"
  echo "        DOCKER-USER (e confira a Security List da nuvem)."
fi
persistir_regras_fst() {
  local arquivo="$1"
  # Symlink plantado (pos-2.29.0 item 30): rules.v4/v6 ou a
  # pasta como link faziam o sudo ler/gravar no alvo errado
  # (ou o mv trocar o link e a regra sumir no reboot). Link
  # aqui e erro alto, nao caminho a seguir.
  if sudo test -L /etc/iptables || sudo test -L "$arquivo"; then
    echo "ERRO: $arquivo (ou /etc/iptables) e um link simbolico."
    echo "Nao persisto regra de firewall seguindo link. Confira"
    echo "o caminho e rode de novo."
    exit 1
  fi
  sudo install -d -m 0755 /etc/iptables
  if ! sudo test -f "$arquivo"; then
    printf '*filter\n:INPUT ACCEPT [0:0]\n:FORWARD ACCEPT [0:0]\n:OUTPUT ACCEPT [0:0]\nCOMMIT\n' \
      | sudo tee "$arquivo" >/dev/null
  fi
  # Pos-2.28.0 item 27: a regra tem que cair na tabela *filter,
  # como PRIMEIRA regra INPUT (antes de REJECT/DROP existente).
  # O awk antigo ligava "na_filter" no *filter e nunca desligava:
  # com *filter sem :INPUT (ou tabelas em outra ordem) a regra
  # podia nascer na tabela seguinte, e copia antiga na tabela
  # errada fazia o grep pular a insercao certa. Agora: buffer do
  # arquivo inteiro, remove TODA copia da nossa linha (qualquer
  # tabela/posicao) e reinsere uma so, no lugar certo; *filter
  # sem :INPUT ganha a declaracao; sem *filter, cria no fim.
  # Temporario imprevisivel no mesmo diretorio (nome fixo em
  # /etc/iptables era previsivel p/ symlink de outro processo).
  local perm_antes
  perm_antes="$(sudo stat -c '%a' "$arquivo" 2>/dev/null || echo 644)"
  # Linhas antigas de 80/443 em INPUT (item 23) saem do
  # persistido junto: senao voltavam no reboot mesmo com a
  # regra ao vivo removida acima.
  local linhas_remover=""
  for regra in "${regras_remover[@]}"; do
    linhas_remover="${linhas_remover:+$linhas_remover|}-A INPUT $regra -j ACCEPT"
  done
  for regra in "${regras_fst[@]}"; do
    local linha="-A INPUT $regra -j ACCEPT"
    local tmp_regras
    tmp_regras="$(sudo mktemp "$arquivo.tmp-fst.XXXXXX")"
    sudo awk -v linha="$linha" -v remover="$linhas_remover" '
      BEGIN { qtd = split(remover, partes, "|")
              for (k = 1; k <= qtd; k++) remover_set[partes[k]] = 1 }
      { linhas[++n] = $0 }
      END {
        # Localiza a tabela *filter e a declaracao :INPUT dela.
        tabela = ""; ini_filter = 0; fim_filter = 0; decl_input = 0
        for (i = 1; i <= n; i++) {
          l = linhas[i]
          sub(/\r$/, "", l)
          if (l ~ /^\*[a-z]+[ \t]*$/) {
            tabela = substr(l, 2)
            sub(/[ \t]*$/, "", tabela)
            if (tabela == "filter" && !ini_filter) ini_filter = i
            continue
          }
          if (tabela == "filter" && l == "COMMIT" && ini_filter && !fim_filter)
            fim_filter = i
          if (tabela == "filter" && ini_filter && !fim_filter &&
              l ~ /^:INPUT[ \t]/ && !decl_input)
            decl_input = i
        }
        inserida = 0
        for (i = 1; i <= n; i++) {
          l = linhas[i]
          sub(/\r$/, "", l)
          if (l == linha || (l in remover_set)) continue
          print linhas[i]
          if (!inserida && decl_input && i == decl_input) {
            print linha; inserida = 1
          } else if (!inserida && ini_filter && !decl_input &&
                     i == ini_filter) {
            print ":INPUT ACCEPT [0:0]"
            print linha; inserida = 1
          }
        }
        if (!inserida) {
          print "*filter"
          print ":INPUT ACCEPT [0:0]"
          print ":FORWARD ACCEPT [0:0]"
          print ":OUTPUT ACCEPT [0:0]"
          print linha
          print "COMMIT"
        }
      }
    ' "$arquivo" | sudo tee "$tmp_regras" >/dev/null
    sudo chmod "$perm_antes" "$tmp_regras"
    sudo mv "$tmp_regras" "$arquivo"
    # Confere o resultado: exatamente uma copia, dentro da
    # *filter e antes do COMMIT dela. Nao conferiu = erro alto,
    # nao sucesso silencioso com regra morta no reboot.
    if ! sudo awk -v linha="$linha" '
      /^\*[a-z]+[ \t]*$/ { tabela = substr($0, 2); sub(/[ \t]*$/, "", tabela); next }
      $0 == linha { total++; if (tabela == "filter") na_filter++ }
      END { exit !(total == 1 && na_filter == 1) }
    ' "$arquivo"; then
      echo "ERRO: nao consegui persistir a regra '$linha' na"
      echo "tabela *filter de $arquivo. Confira o arquivo e rode de novo."
      exit 1
    fi
  done
}
persistir_regras_fst /etc/iptables/rules.v4
if command -v ip6tables >/dev/null 2>&1; then
  persistir_regras_fst /etc/iptables/rules.v6
fi

# Hash da config montada ANTES de subir (item 33): recriar
# caddy+coturn em TODA rodada derrubava sessoes/voz de quem
# estava usando, mesmo sem nada ter mudado.
# sudo OBRIGATORIO no hash: coturn.conf e 600 do nobody (65534),
# entao sha256sum como usuario comum devolvia VAZIO — o carimbo
# gravava "coturn " e trocar o TURN_PASS nunca recriava o coturn
# (segredo novo no FST, velho no coturn, voz morta com "sucesso").
hash_config() { sudo sha256sum "$1" 2>/dev/null | cut -d' ' -f1; }
hash_valido() {
  case "$1" in *[!0-9a-f]*|"") return 1 ;; esac
  [ "${#1}" = "64" ]
}
gerar_coturn_conf
carimbo=".fst-nuvem-config.sha256"
caddy_hash="$(hash_config Caddyfile)"
coturn_hash="$(hash_config coturn.conf)"
if ! hash_valido "$caddy_hash" || ! hash_valido "$coturn_hash"; then
  echo "ERRO: nao consegui ler/hashar Caddyfile/coturn.conf"
  echo "(hash vazio/invalido). Sem hash confiavel nao sei se a"
  echo "config mudou, entao nao subo nem anuncio sucesso."
  exit 1
fi
echo "Conferindo o docker-compose.yml..."
sudo docker compose config -q
# Build so quando as entradas mudam (24): "up --build" em toda
# rodada recompilava/recriava o fst e derrubava quem estava em
# voz, mesmo sem mudanca nenhuma. Carimbo do hash das entradas
# (Dockerfile/.dockerignore/Cargo/src/web) + imagem existente =
# sobe sem build; carimbo so grava apos as conferencias abaixo.
carimbo_build=".fst-nuvem-build.sha256"
# Hash inclui symlink (alvo) e MODO (pos-2.29.0 item 30):
# find -type f pulava link (trocar o alvo nao mudava o hash e
# a imagem velha subia) e sha256sum nao ve bit executavel
# (script que vira executavel mudava a imagem sem mudar hash).
build_hash="$({
  find .dockerignore Dockerfile Cargo.toml Cargo.lock src web \
    \( -type f -o -type l \) -printf '%m %y %p -> %l\n' 2>/dev/null | sort
  find .dockerignore Dockerfile Cargo.toml Cargo.lock src web \
    -type f -print0 2>/dev/null | sort -z | xargs -0 sha256sum 2>/dev/null
} | sha256sum | cut -d' ' -f1)"
precisa_build=1
if hash_valido "$build_hash" && [ -f "$carimbo_build" ] \
   && grep -qx "$build_hash" "$carimbo_build" \
   && { sudo docker image inspect fst-fst >/dev/null 2>&1 \
        || [ -n "$(sudo docker compose images -q fst 2>/dev/null)" ]; }; then
  precisa_build=0
fi
# Containers que JA existiam antes do up (pos-2.28.0 item 5):
# sem carimbo, so da p/ assumir "o up criou com a config atual"
# se nao havia container antes. Container pre-existente +
# carimbo ausente (apagado, versao antiga, restaurado) com
# TURN_PASS rotacionado: o up comum NAO recria o coturn (so o
# conteudo do conf montado mudou), o health passa com o segredo
# velho em memoria e o carimbo gravava sucesso p/ sempre.
caddy_id_pre="$(sudo docker compose ps -aq caddy 2>/dev/null || true)"
coturn_id_pre="$(sudo docker compose ps -aq coturn 2>/dev/null || true)"
if [ "$precisa_build" = "1" ]; then
  echo "Compilando e subindo (primeira vez demora alguns minutos)..."
  sudo docker compose up -d --build
else
  echo "Servidor sem mudanca nas entradas do build: subindo sem recompilar."
  sudo docker compose up -d
fi
# Config montada mudou (Caddyfile/coturn.conf) nem sempre recria o
# container no up comum (29): recria SO o servico cuja config
# mudou de verdade. Volumes (certificados/dados) ficam intactos;
# imagens pinadas por digest nao flutuam sozinhas — atualizar e
# deliberado, trocando o digest no docker-compose.yml.
# Carimbo do que esta valendo: sem ele E sem container anterior,
# o up acima ja criou com a config atual. Sem carimbo MAS com
# container pre-existente que o up nao recriou, a config em
# memoria e desconhecida: recria p/ valer a atual (item 5).
# O carimbo so e gravado DEPOIS das conferencias de
# saude/TURN/HTTPS abaixo: gravar antes marcava config como
# aplicada mesmo com a subida falhando, e a rodada seguinte nao
# recriava mais nada.
recriar_se_mudou() {
  local servico="$1" hash="$2" id_pre="${3:-}" id_antes id_depois
  if [ -f "$carimbo" ]; then
    grep -qx "$servico $hash" "$carimbo" && return 0
    echo "$servico: config mudou, recriando p/ valer."
  else
    [ -n "$id_pre" ] || return 0
    id_antes="$(sudo docker compose ps -q "$servico" 2>/dev/null || true)"
    # O up ja recriou (ID trocou): config atual ja esta valendo.
    if [ -n "$id_antes" ] && [ "$id_antes" != "$id_pre" ]; then
      return 0
    fi
    echo "$servico: sem carimbo e container anterior nao recriado"
    echo "pelo up; recriando p/ a config atual valer de verdade."
  fi
  id_antes="$(sudo docker compose ps -q "$servico" 2>/dev/null || true)"
  sudo docker compose up -d --no-deps --force-recreate "$servico"
  id_depois="$(sudo docker compose ps -q "$servico" 2>/dev/null || true)"
  # Sucesso so apos conferir: container novo de verdade (ID
  # trocou), nao o velho rodando com a config/segredo antigo.
  if [ -z "$id_depois" ] ||
     { [ -n "$id_antes" ] && [ "$id_depois" = "$id_antes" ]; }; then
    echo "ERRO: $servico nao foi recriado com a config nova"
    echo "(container nao trocou). Estado e logs:"
    sudo docker compose ps || true
    sudo docker compose logs --tail 50 "$servico" || true
    exit 1
  fi
}
recriar_se_mudou caddy "$caddy_hash" "$caddy_id_pre"
recriar_se_mudou coturn "$coturn_hash" "$coturn_id_pre"
# External-ip de verdade no container (item 7): IP atualizado no
# .env muda o comando e o compose deveria recriar o coturn no
# up; se nao recriou (ou recriou com o velho), forca e confere
# de novo. Relay anunciando IP velho nao passa como sucesso.
turn_ip_env="$(env_get TURN_EXTERNAL_IP)"
coturn_cmd="$(sudo docker inspect \
  --format '{{json .Config.Cmd}}' \
  "$(sudo docker compose ps -q coturn 2>/dev/null)" 2>/dev/null || true)"
case "$coturn_cmd" in
  *'"--external-ip='"$turn_ip_env"'"'*) ;;
  *)
    echo "coturn rodando sem --external-ip=$turn_ip_env (IP do"
    echo ".env); recriando p/ o relay anunciar o IP certo."
    sudo docker compose up -d --no-deps --force-recreate coturn
    coturn_cmd="$(sudo docker inspect \
      --format '{{json .Config.Cmd}}' \
      "$(sudo docker compose ps -q coturn 2>/dev/null)" 2>/dev/null || true)"
    case "$coturn_cmd" in
      *'"--external-ip='"$turn_ip_env"'"'*) ;;
      *)
        echo "ERRO: o coturn nao subiu com --external-ip=$turn_ip_env."
        echo "Sem isso o relay anuncia IP errado/morto e a voz de"
        echo "fora nao conecta. Estado e logs:"
        sudo docker compose ps || true
        sudo docker compose logs --tail 50 coturn || true
        exit 1
        ;;
    esac
    ;;
esac

# Healthcheck de verdade (Etapa D item 59): so anuncia "no ar"
# depois que o servidor responde dentro do container; se nao
# responder, mostra o estado/logs e sai com erro.
echo "Aguardando o servidor responder..."
saude_ok=0
for _ in $(seq 1 30); do
  # Porta do container (${FST_PORT:-3000}), nao 3000 fixo: FST_PORT
  # trocado no .env mudava o servidor e a conferencia batia no vazio.
  corpo=$(sudo docker compose exec -T fst sh -c \
       'curl -q -fsS --noproxy "*" --max-time 3 "http://127.0.0.1:${FST_PORT:-3000}/api/health"' \
       2>/dev/null) || corpo=""
  if [ "$(printf '%s' "$corpo" | tr -d '[:space:]')" = '{"status":"ok"}' ]; then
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
  lembrete_security_list
  exit 1
fi
# Prova STUN de verdade (item 33): TCP aberto nao prova que o
# coturn responde UDP nem que o relay funciona. Binding request
# STUN (tipo 0x0001, magic 0x2112A442) e espera a resposta
# 0x0101. Isto prova o coturn respondendo NESTA maquina — nao
# prova a Security List nem o relay de fora (so um teste de voz
# de outra rede prova; o banner final diz isso).
stun_ok=0
for _ in 1 2 3; do
  resposta="$(timeout 4 bash -c '
    exec 3<>/dev/udp/127.0.0.1/3478
    printf "\000\001\000\000\041\022\244\102fstfstfstfst" >&3
    head -c 20 <&3 | od -An -tx1 | tr -d " \n"
  ' 2>/dev/null || true)"
  case "$resposta" in
    0101*) stun_ok=1; break ;;
  esac
  sleep 2
done
if [ "$stun_ok" != "1" ]; then
  echo "[AVISO] O coturn ouve TCP 3478, mas nao respondeu ao STUN"
  echo "        UDP local: a voz de quem esta atras de NAT pode"
  echo "        nao conectar. Logs: sudo docker compose logs coturn"
  lembrete_security_list
fi
sudo docker compose ps
DOMAIN="$(env_get DOMAIN)"
# HTTPS conferido sem depender de hairpin (24): curl daqui p/ o
# proprio dominio/IP publico pode falhar na nuvem (a VM nao
# alcanca o proprio IP publico) mesmo com o site no ar p/ todo
# mundo — e, quando funciona, tambem nao prova a Security List.
# Entao: tenta o caminho publico E o local (--resolve p/
# 127.0.0.1, certificado valido do dominio no Caddy). Publico ok
# = caminho inteiro provado daqui. So local ok apos algumas
# tentativas = Caddy/certificado/servidor provados, caminho de
# fora NAO provado (hairpin/DNS/Security List): avisa e segue,
# sem anunciar sucesso de fora nem derrubar instalacao boa.
echo "Conferindo o HTTPS (https://$DOMAIN/api/health)..."
https_ok=0
https_local_ok=0
for _ in $(seq 1 15); do
  if saude_fst_url "https://$DOMAIN/api/health" 5; then
    https_ok=1
    break
  fi
  if saude_fst_url "https://$DOMAIN/api/health" 5 \
       --resolve "$DOMAIN:443:127.0.0.1"; then
    https_local_ok=$((https_local_ok + 1))
    # Certificado ja vale localmente: da algumas chances ao
    # caminho publico e depois conclui hairpin/sem prova externa.
    [ "$https_local_ok" -ge 3 ] && break
  fi
  sleep 4
done
if [ "$https_ok" != "1" ] && [ "$https_local_ok" -ge 3 ]; then
  echo "[AVISO] HTTPS responde localmente com certificado do dominio,"
  echo "        mas nao pelo caminho publico a partir desta maquina"
  echo "        (hairpin da nuvem, DNS ainda propagando ou Security"
  echo "        List fechada). NAO provei o acesso de fora: teste"
  echo "        https://$DOMAIN de outra rede (ex.: dados moveis) e"
  echo "        confira DNS/Security List se nao abrir."
  lembrete_security_list
elif [ "$https_ok" != "1" ]; then
  echo "ERRO: o servidor responde por dentro, mas https://$DOMAIN/api/health"
  echo "nao respondeu nem localmente com certificado. Confira: DNS do"
  echo "dominio apontando p/ esta maquina, Security List da Oracle"
  echo "(80/443 tcp, 443 udp) e aguarde o certificado do Caddy."
  echo "Logs: sudo docker compose logs caddy"
  lembrete_security_list
  exit 1
fi
# Carimbo = config APLICADA (pos-2.30.1 item 23), nao prova de
# fora. Chegar aqui ja exige saude do servidor, coturn ouvindo,
# external-ip conferido no container e HTTPS respondendo (local
# com certificado ou publico) — falha dura sai com erro antes.
# A versao anterior so carimbava com prova EXTERNA (STUN +
# HTTPS publico): atras de hairpin (a VM nao alcanca o proprio
# IP publico) a prova nunca vinha, o carimbo nunca gravava e
# TODA rodada recompilava/recriava fst/caddy/coturn, derrubando
# quem estava em voz. Agora carimba o aplicado e a prova de
# fora continua sendo RECONFERIDA a cada rodada (STUN, HTTPS
# publico e IP reconferido acima), com aviso e banner honesto
# quando nao prova — sem loop de recriacao. Trocar
# TURN_PASS/Caddyfile muda o hash e recria do mesmo jeito.
sucesso_provado=1
[ "$stun_ok" = "1" ] || sucesso_provado=0
[ "$https_ok" = "1" ] || sucesso_provado=0
# Relay com IP nao reconferido nao e sucesso (item 7): pode
# estar anunciando IP morto sem ninguem saber.
[ "$IP_NAO_CONFERIDO" = "1" ] && sucesso_provado=0
if ! printf 'caddy %s\ncoturn %s\n' "$caddy_hash" "$coturn_hash" \
     > "$carimbo"; then
  echo "[AVISO] Nao consegui gravar $carimbo; a proxima rodada"
  echo "        pode recriar caddy/coturn sem necessidade."
fi
if hash_valido "$build_hash"; then
  if ! printf '%s\n' "$build_hash" > "$carimbo_build"; then
    echo "[AVISO] Nao consegui gravar $carimbo_build; a proxima"
    echo "        rodada pode recompilar sem necessidade."
  fi
fi
if [ "$sucesso_provado" != "1" ]; then
  echo "[AVISO] Sem prova completa de fora (STUN/HTTPS publico/"
  echo "        IP reconferido): o carimbo gravado e so da"
  echo "        config aplicada localmente. A proxima rodada"
  echo "        reconfere tudo de novo sem recriar a toa."
  echo "        Teste de outra rede e rode este script de novo"
  echo "        p/ fechar a conferencia."
fi
echo
echo "=================================================="
if [ "$sucesso_provado" = "1" ]; then
  echo "  FST no ar: https://$DOMAIN"
else
  echo "  FST subiu, mas o acesso DE FORA nao foi provado daqui:"
  echo "  https://$DOMAIN (teste de outra rede; ver avisos acima)"
fi
echo "  Mande esse link + a senha do servidor aos amigos."
echo "  No app de PC, use esse endereco como servidor."
echo "  Lembre de abrir na Security List da Oracle (senao ninguem"
echo "  acessa / a voz nao conecta):"
echo "    80/tcp, 443/tcp, 443/udp (site HTTPS)"
echo "    3478/tcp e 3478/udp (TURN)"
echo "    49152-65535/udp (faixa de relay do TURN — sem ela a voz"
echo "    de quem esta atras de NAT nao conecta)"
echo "  As conferencias daqui sao locais (HTTPS/STUN nesta"
echo "  maquina): elas NAO provam a Security List nem o relay de"
echo "  fora. Teste entrando em voz de outra rede (ex.: dados"
echo "  moveis) p/ confirmar a voz de verdade."
echo "=================================================="
