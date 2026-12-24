#!/usr/bin/env bash
# FST — Discord caseiro v2 (Linux/macOS), modo casa/LAN.
# Etapa D (64): respeita FST_PORT, avisa/pede senha da LAN e so
# anuncia "no ar" (e abre o navegador) depois que /api/health
# responde — antes anunciava e abria no escuro apos 6s fixos.
set -u
# Symlink p/ este script (pos-2.29.0 item 30): dirname do LINK
# apontava p/ outra pasta e o cargo rodava fora do projeto.
# Resolve o caminho real (readlink -f no GNU; laco manual no
# macOS, que nao tem -f) e entra na pasta de verdade.
_fst_script="$0"
while [ -L "$_fst_script" ]; do
  _fst_dir="$(cd "$(dirname "$_fst_script")" && pwd)" || exit 1
  _fst_script="$(readlink "$_fst_script")"
  case "$_fst_script" in /*) ;; *) _fst_script="$_fst_dir/$_fst_script" ;; esac
done
cd "$(dirname "$_fst_script")" || exit 1
unset _fst_script _fst_dir
# Variavel herdada VAZIA (pos-2.29.0 item 15): FST_SENHA="" /
# FST_BIND="" no ambiente nao e "sem senha/sem bind" p/ o
# servidor — ele recusa os dois como erro de configuracao e a
# subida morria depois de compilar, com o anuncio dizendo o
# contrario. Vazia = apagada aqui, com aviso honesto; quem
# quer senha define uma de verdade (ou responde ao pedido).
for _fst_var in FST_SENHA FST_BIND FST_LAN FST_PORT FST_DONO_SENHA; do
  # Senha so-espacos tambem e recusada pelo servidor (item 8);
  # FST_BIND/FST_LAN so-espacos ja tem tratamento proprio abaixo
  # (aparar + aviso), entao aqui so a vazia mesmo p/ eles.
  case "$_fst_var" in
    FST_SENHA|FST_DONO_SENHA|FST_PORT)
      if [ -n "${!_fst_var+x}" ] && [ -z "${!_fst_var//[[:space:]]/}" ]; then
        echo "[AVISO] $_fst_var estava definida mas VAZIA/so-espacos no ambiente; ignorando (vale como nao definida)."
        unset "$_fst_var"
      fi
      ;;
    *)
      if [ -n "${!_fst_var+x}" ] && [ -z "${!_fst_var}" ]; then
        echo "[AVISO] $_fst_var estava definida mas VAZIA no ambiente; ignorando (vale como nao definida)."
        unset "$_fst_var"
      fi
      ;;
  esac
done
unset _fst_var
# CARGO_TARGET_DIR herdado (pos-2.29.0 item 16): o cargo
# compilava p/ outra pasta e este script executava o binario
# VELHO de ./target/release. Neutralizado: build e execucao
# sempre na mesma pasta do projeto.
if [ -n "${CARGO_TARGET_DIR:-}" ]; then
  echo "[AVISO] CARGO_TARGET_DIR do ambiente ignorado neste lancador (build e execucao ficam em ./target)."
  unset CARGO_TARGET_DIR
fi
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

# Trava de instancia por porta (item 7): duas ligacoes ao mesmo
# tempo na mesma porta passavam juntas pela conferencia de porta
# ocupada (o servidor ainda compilando nao escuta), uma ligava e
# a outra adotava o servidor alheio (health ok, senha errada) ou
# apagava o link da vencedora ao morrer. A trava e pega ANTES de
# senha/compilacao/link: a segunda ligacao avisa e sai sem tocar
# em servidor/link nenhum. flock no fd 9 (filhos herdam: servidor
# orfao segurando a porta segura a trava junto); sem flock
# (macOS), mkdir atomico com dono conferido e trava velha
# reclamada so se o dono morreu ou o PID foi reutilizado.
TRAVA_LIGACAO_DIR=""
TRAVA_LIGACAO_TOKEN=""
liberar_trava_ligacao() {
  if [ -n "$TRAVA_LIGACAO_DIR" ] && [ -f "$TRAVA_LIGACAO_DIR/dono" ] \
     && [ "$(cat "$TRAVA_LIGACAO_DIR/dono" 2>/dev/null)" \
          = "$$ $TRAVA_LIGACAO_TOKEN" ]; then
    rm -rf "$TRAVA_LIGACAO_DIR"
  fi
  TRAVA_LIGACAO_DIR=""
}
pegar_trava_ligacao() {
  # $1 = porta. 0 = pegou, 1 = outra ligacao viva, 2 = erro.
  mkdir -p ferramentas 2>/dev/null || return 2
  if command -v flock >/dev/null 2>&1; then
    exec 9>"ferramentas/.fst-ligacao-$1.lock" || return 2
    flock -n 9 || return 1
    return 0
  fi
  local dir="ferramentas/fst-ligacao-$1.lock"
  local dono_pid cmd_dono
  TRAVA_LIGACAO_TOKEN="$$-$(date +%s)"
  for _ in 1 2 3; do
    if mkdir "$dir" 2>/dev/null; then
      if ! printf '%s %s\n' "$$" "$TRAVA_LIGACAO_TOKEN" \
           > "$dir/dono"; then
        rm -rf "$dir"
        return 2
      fi
      TRAVA_LIGACAO_DIR="$dir"
      trap liberar_trava_ligacao EXIT
      return 0
    fi
    dono_pid=""
    if [ -f "$dir/dono" ]; then
      read -r dono_pid _ < "$dir/dono" || dono_pid=""
    fi
    case "$dono_pid" in
      ''|*[!0-9]*)
        # Dono ausente/corrompido (2.40.1): trava nova pode estar
        # gravando o dono; antiga (>15s) e orfa, reclama abaixo.
        mtime="$(stat -f %m "$dir" 2>/dev/null \
          || stat -c %Y "$dir" 2>/dev/null || echo 0)"
        agora="$(date +%s 2>/dev/null || echo 0)"
        case "$mtime$agora" in *[!0-9]*) return 1 ;; esac
        if [ "$mtime" -le 0 ] || [ $((agora - mtime)) -le 15 ]; then
          return 1
        fi
        dono_pid=""
        ;;
    esac
    if [ -n "$dono_pid" ] && kill -0 "$dono_pid" 2>/dev/null; then
      cmd_dono="$(ps -p "$dono_pid" -o command= 2>/dev/null || true)"
      case "$cmd_dono" in
        *iniciar*.sh*|'') return 1 ;;
      esac
      # PID vivo mas de outro programa: reutilizado, trava velha.
    fi
    # Dono morto: renomeia (so um reclamante vence) e tenta de novo.
    mv "$dir" "$dir.velha-$$" 2>/dev/null || return 1
    rm -rf "$dir.velha-$$"
  done
  return 1
}
conferir_trava_ligacao() {
  # $1 = porta, $2 = como usar outra porta neste modo.
  pegar_trava_ligacao "$1"
  case "$?" in
    0) ;;
    1)
      echo "[ERRO] Ja tem uma ligacao do FST na porta $1 (outra"
      echo "       janela/terminal aberto, compilando ou no ar)."
      echo "       Nao vou tocar no servidor nem no link dela."
      echo "       Feche a outra ligacao ou use outra porta: $2"
      exit 1
      ;;
    *)
      echo "[ERRO] Nao consegui criar a trava de ligacao em"
      echo "       ferramentas/ (permissao/disco?). Sem trava, duas"
      echo "       ligacoes na mesma porta se atropelam: nao subo."
      exit 1
      ;;
  esac
}

conferir_trava_ligacao "$PORTA" "FST_PORT=3001 ./iniciar.sh"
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
# Espacos nas bordas (pos-2.29.0 item 17): o servidor faz trim
# de FST_BIND/FST_LAN antes de interpretar; anunciar sem trim
# dizia "LAN aberta" p/ " 127.0.0.1 " (loopback de verdade) e
# escondia " 0.0.0.0 ". Normaliza igual ao servidor e exporta
# ja limpo.
aparar() {
  local v="$1"
  v="${v#"${v%%[![:space:]]*}"}"
  v="${v%"${v##*[![:space:]]}"}"
  printf '%s' "$v"
}
if [ -n "${FST_BIND:-}" ]; then
  FST_BIND="$(aparar "$FST_BIND")"
  export FST_BIND
  if [ -z "$FST_BIND" ]; then
    echo "[AVISO] FST_BIND so tinha espacos; ignorando (vale o FST_LAN deste modo)."
    unset FST_BIND
  fi
fi
FST_LAN="$(aparar "$FST_LAN")"
if [ -z "$FST_LAN" ]; then
  # So espacos (pos-2.30.1 item 17): exportar "" fazia o
  # servidor recusar a subida depois de compilar. Espaco so =
  # nao definida: vale o padrao deste modo (LAN aberta), com
  # aviso — igual ao INICIAR.bat.
  echo "[AVISO] FST_LAN so tinha espacos; ignorando (vale o padrao deste modo: rede local aberta)."
  FST_LAN=1
fi
export FST_LAN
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
# Endereco do health conforme o bind (pos-2.34.1 item 12):
# FST_BIND=::1 ou IP especifico da LAN nao escuta em 127.0.0.1 —
# conferir sempre em 127.0.0.1 nunca respondia e este script
# matava o servidor saudavel apos 60s. Mapeamento: sem bind ou
# 0.0.0.0 = loopback IPv4; :: = loopback IPv6 (com reserva
# IPv4, bind :: pode ser dual-stack); ::1 = [::1]; IP
# especifico = ele mesmo (IPv6 entre colchetes). Bind invalido
# o servidor recusa na subida; aqui ele so monta a URL.
HEALTH_HOSTS="127.0.0.1"
# Bind com caractere fora de IP nao entra na URL (nem expande
# glob na lista de hosts): o servidor recusa esse bind na
# subida e o health em loopback so acompanha o erro dele.
case "${FST_BIND:-}" in
  *[!0-9A-Fa-f:.\[\]]*) FST_BIND_HEALTH="" ;;
  *) FST_BIND_HEALTH="${FST_BIND:-}" ;;
esac
case "$FST_BIND_HEALTH" in
  ''|0.0.0.0|127.0.0.1) HEALTH_HOSTS="127.0.0.1" ;;
  ::) HEALTH_HOSTS="[::1] 127.0.0.1" ;;
  ::1) HEALTH_HOSTS="[::1]" ;;
  *:*)
    case "$FST_BIND_HEALTH" in
      \[*) HEALTH_HOSTS="$FST_BIND_HEALTH" ;;
      *) HEALTH_HOSTS="[$FST_BIND_HEALTH]" ;;
    esac
    ;;
  *) HEALTH_HOSTS="$FST_BIND_HEALTH" ;;
esac
# Health de verdade (item 35): corpo do FST, nao qualquer 200.
saude_fst() {
  # --noproxy: health local nunca vai pelo proxy do ambiente.
  # Corpo EXATO (pos-2.29.0 item 30): substring "status":"ok"
  # dentro de outro JSON/servico passava como se fosse o FST.
  local corpo
  corpo="$(curl -q -fsS --noproxy '*' --max-time "$2" "$1" 2>/dev/null)" || return 1
  corpo="$(printf '%s' "$corpo" | tr -d '[:space:]')"
  [ "$corpo" = '{"status":"ok"}' ]
}
# Comprimento em CARACTERES (pos-2.29.0 item 30): ${#var} conta
# bytes em locale C e caracteres em UTF-8 — o aviso de senha
# curta mudava conforme o locale do terminal. wc -m com locale
# UTF-8 disponivel; sem nenhum, cai p/ bytes (aviso a menos,
# nunca a mais p/ senha multibyte... bytes >= caracteres).
comprimento_texto() {
  local n
  n="$(printf '%s' "$1" | LC_ALL=C.UTF-8 wc -m 2>/dev/null | tr -d ' ')"
  case "$n" in ''|*[!0-9]*)
    n="$(printf '%s' "$1" | LC_ALL=en_US.UTF-8 wc -m 2>/dev/null | tr -d ' ')" ;;
  esac
  case "$n" in ''|*[!0-9]*) n="${#1}" ;; esac
  printf '%s' "$n"
}

# Senha da LAN (item 64): sem FST_SENHA, qualquer um no Wi-Fi entra
# so com apelido. Oferece definir oculta; Enter pula com aviso.
if [ -z "${FST_SENHA:-}" ] && [ -t 0 ]; then
  senha_tmp=""
  IFS= read -rsp "Senha do servidor na rede local (oculta; Enter = sem senha): " senha_tmp || senha_tmp=""
  echo
  # So-espacos digitado = vazio (item 26): passava daqui e o
  # servidor recusava a subida DEPOIS de compilar. Senha com
  # espacos internos/de borda e de verdade nao e aparada.
  if [ -n "$senha_tmp" ] && [ -z "${senha_tmp//[[:space:]]/}" ]; then
    echo "[AVISO] Senha so tinha espacos; vale como sem senha."
    senha_tmp=""
  fi
  if [ -n "$senha_tmp" ]; then
    FST_SENHA="$senha_tmp"
    export FST_SENHA
    echo "Senha definida para esta ligação (amigos da rede digitam ao entrar)."
  else
    echo "[AVISO] Sem senha: qualquer pessoa na sua rede local entra só com apelido."
  fi
  unset senha_tmp
fi

if [ -n "${FST_SENHA:-}" ] && [ "$(comprimento_texto "$FST_SENHA")" -lt 12 ]; then
  echo "[AVISO] A senha do servidor tem menos de 12 caracteres (rede local em HTTP puro). Considere uma senha longa."
fi
if [ -n "${FST_DONO_SENHA:-}" ] && [ "$(comprimento_texto "$FST_DONO_SENHA")" -lt 12 ]; then
  echo "[AVISO] A senha de DONO tem menos de 12 caracteres (poderes de moderacao). Considere uma senha longa e diferente da do servidor."
fi
if [ -n "${FST_DONO_SENHA:-}" ] && [ -n "${FST_SENHA:-}" ] \
   && [ "$FST_DONO_SENHA" = "$FST_SENHA" ]; then
  echo "[ERRO] A senha de dono nao pode ser igual a senha do servidor."
  exit 1
fi

# Porta ocupada conferida ANTES de compilar (pos-2.29.0 item
# 30): antes so descobria depois do build, com o servidor
# morrendo na subida. /dev/tcp pega listener IPv4; ss (quando
# existe) pega tambem IPv6-only.
if (exec 3<>"/dev/tcp/127.0.0.1/$PORTA") 2>/dev/null \
   || { command -v ss >/dev/null 2>&1 \
        && ss -ltn 2>/dev/null | grep -Eq "[:.]${PORTA}[[:space:]]"; }; then
  echo "[ERRO] A porta $PORTA ja esta ocupada — provavelmente ja tem um FST"
  echo "       (ou outro programa) aberto. Feche o outro e rode de novo,"
  echo "       ou use outra porta:  FST_PORT=3001 ./iniciar.sh"
  exit 1
fi

echo "Compilando o servidor (na primeira vez demora alguns minutos)..."
# Cargo SEM as senhas no ambiente (item 13): build script/
# proc-macro de dependencia herdava FST_SENHA/FST_DONO_SENHA.
# O servidor abaixo continua recebendo as duas.
if ! env -u FST_SENHA -u FST_DONO_SENHA cargo build --release --locked; then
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
  for health_host in $HEALTH_HOSTS; do
    if saude_fst "http://$health_host:$PORTA/api/health" 2; then
      saude_ok=1
      break
    fi
  done
  [ "$saude_ok" = "1" ] && break
  sleep 1
done
if [ "$saude_ok" != "1" ]; then
  echo "[ERRO] O servidor não respondeu ao health (bind ${FST_BIND:-padrao}, porta $PORTA) em 60s."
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
echo "  Você:           http://${HEALTH_HOSTS%% *}:$PORTA"
if [ "$LAN_ABERTA" = "1" ]; then
  # IPv6 especifico na URL exige colchetes (item 24):
  # http://fe80::1:3000 nao e endereco valido p/ colar.
  case "$LAN_ENDERECO" in
    *:*)
      case "$LAN_ENDERECO" in
        \[*) ;;
        *) LAN_ENDERECO="[$LAN_ENDERECO]" ;;
      esac
      ;;
  esac
  echo "  Amigos na rede: http://$LAN_ENDERECO:$PORTA"
fi
echo "  Deixe este terminal aberto. Encerrar: Ctrl+C"
echo "=================================================="
# 2.40.4: navegador so com FST_ABRIR_NAVEGADOR=1 (cliente e o app)
if [ "${FST_ABRIR_NAVEGADOR:-}" = "1" ]; then
  if command -v xdg-open >/dev/null 2>&1; then
    xdg-open "http://${HEALTH_HOSTS%% *}:$PORTA" >/dev/null 2>&1 || true
  elif command -v open >/dev/null 2>&1; then
    open "http://${HEALTH_HOSTS%% *}:$PORTA" >/dev/null 2>&1 || true
  fi
fi

wait "$pid_servidor"
codigo=$?
echo "O servidor foi encerrado (codigo $codigo)."
exit "$codigo"
