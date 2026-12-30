#!/usr/bin/env bash
# FST — Discord caseiro v2 · MODO LINK (Linux/macOS)
#
# Sobe o servidor FST + um túnel HTTPS da Cloudflare (cloudflared, quick
# tunnel, sem conta) e mostra o link https pronto para mandar aos amigos,
# junto da senha do servidor. Ctrl+C encerra servidor e túnel juntos.
#
# Senha: neste modo ela é EXIGIDA. Se FST_SENHA não estiver definida, uma
# senha forte e legível (6 palavras de uma lista de 128 + número de 4
# dígitos, ~55 bits, sorteados de /dev/urandom) é gerada só para esta ligação e
# mostrada no console.
# FST_DONO_SENHA é opcional e nunca é gerada sozinha (o script oferece
# definir na hora, se você quiser).
#
# O cloudflared é de VERSÃO FIXA, baixado SOMENTE da origem oficial
# (github.com/cloudflare/cloudflared releases) para ferramentas/, com
# SHA-256 conferido antes de rodar (segurança S3). Se não conferir,
# apaga, avisa e não roda; o servidor local continua no ar.
# Para atualizar no futuro: troque CLOUDFLARED_VERSAO e os hashes em
# sha256_esperado_cloudflared pelos da página oficial da release nova
# ("SHA256 Checksums") — versão e hashes juntos, sempre.
set -u
# Symlink p/ este script (pos-2.29.0 item 30): resolve o
# caminho real antes do cd (ver iniciar.sh).
_fst_script="$0"
while [ -L "$_fst_script" ]; do
  _fst_dir="$(cd "$(dirname "$_fst_script")" && pwd)" || exit 1
  _fst_script="$(readlink "$_fst_script")"
  case "$_fst_script" in /*) ;; *) _fst_script="$_fst_dir/$_fst_script" ;; esac
done
cd "$(dirname "$_fst_script")" || exit 1
unset _fst_script _fst_dir
# Variavel herdada VAZIA (pos-2.29.0 item 15): FST_SENHA=""
# gerava senha nova aqui, mas FST_DONO_SENHA=""/FST_PORT=""
# herdados seguiam p/ o servidor/compilacao como erro ou
# valor torto. Vazia = apagada, com aviso (ver iniciar.sh).
for _fst_var in FST_SENHA FST_DONO_SENHA FST_PORT; do
  if [ -n "${!_fst_var+x}" ] && [ -z "${!_fst_var//[[:space:]]/}" ]; then
    echo "[AVISO] $_fst_var estava definida mas VAZIA/so-espacos no ambiente; ignorando (vale como nao definida)."
    unset "$_fst_var"
  fi
done
unset _fst_var
# CARGO_TARGET_DIR herdado (pos-2.29.0 item 16): build numa
# pasta, execucao do binario velho em ./target. Neutralizado.
if [ -n "${CARGO_TARGET_DIR:-}" ]; then
  echo "[AVISO] CARGO_TARGET_DIR do ambiente ignorado neste lancador (build e execucao ficam em ./target)."
  unset CARGO_TARGET_DIR
fi
# Ambiente Git herdado (pos-2.29.0 item 28): GIT_DIR/
# GIT_WORK_TREE/GIT_INDEX_FILE e cia. apontavam o publicar do
# link p/ OUTRO repositorio/indice. Neutralizados aqui; o
# indice temporario do publicar_link e definido por comando.
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_OBJECT_DIRECTORY \
  GIT_ALTERNATE_OBJECT_DIRECTORIES GIT_COMMON_DIR GIT_NAMESPACE \
  GIT_PREFIX GIT_CEILING_DIRECTORIES GIT_DISCOVERY_ACROSS_FILESYSTEM \
  GIT_CONFIG GIT_CONFIG_GLOBAL GIT_CONFIG_SYSTEM GIT_CONFIG_COUNT \
  GIT_CONFIG_PARAMETERS GIT_PROXY_COMMAND GIT_SSH GIT_SSH_COMMAND \
  GIT_SSH_VARIANT GIT_ASKPASS SSH_ASKPASS GIT_EXTERNAL_DIFF \
  GIT_PAGER PAGER GIT_EDITOR GIT_SEQUENCE_EDITOR GIT_MERGE_AUTOEDIT \
  GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_AUTHOR_DATE \
  GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_COMMITTER_DATE \
  GIT_SSL_NO_VERIFY GIT_SSL_CERT GIT_SSL_KEY GIT_SSL_CAINFO \
  GIT_EXEC_PATH GIT_TEMPLATE_DIR GIT_TRACE GIT_TRACE_PACKET \
  GIT_TRACE_CURL GIT_CURL_VERBOSE
# GIT_CONFIG_KEY_n/VALUE_n herdados injetam config (hook/helper).
for _fst_var in $(compgen -e); do
  case "$_fst_var" in
    GIT_CONFIG_KEY_*|GIT_CONFIG_VALUE_*) unset "$_fst_var" ;;
  esac
done
unset _fst_var
# HOME ausente (cron/systemd) nao derruba com set -u (item 40).
[ -n "${HOME:-}" ] && export PATH="$HOME/.cargo/bin:$PATH"

PORTA="${FST_PORT:-3000}"
PASTA_FERRAMENTAS="ferramentas"
# Log unico desta ligacao (item 15): ligacao concorrente nao
# trunca/le o log do tunel alheio.
LOG_TUNEL="$PASTA_FERRAMENTAS/cloudflared-$$.log"

# --- funções puras (testáveis: source neste arquivo não roda o main) --------

# Encerra um filho com escalada e PRAZO (pos-2.28.0 item 26):
# TERM, espera ate 5s, KILL, espera ate 2s e so entao wait — e
# so se ele morreu mesmo. Processo teimoso (ignora TERM, preso
# em D) nao trava a limpeza do link p/ sempre num wait infinito:
# avisa e quem chama segue p/ limpar o link.
encerrar_pid() {
  local pid="${1:-}" i
  [ -n "$pid" ] || return 0
  kill "$pid" 2>/dev/null
  for i in 1 2 3 4 5; do
    kill -0 "$pid" 2>/dev/null || break
    sleep 1
  done
  if kill -0 "$pid" 2>/dev/null; then
    kill -9 "$pid" 2>/dev/null
    for i in 1 2; do
      kill -0 "$pid" 2>/dev/null || break
      sleep 1
    done
  fi
  if kill -0 "$pid" 2>/dev/null; then
    echo "[AVISO] Processo $pid nao encerrou nem com kill -9; seguindo p/ limpar o link (ele pode precisar de kill manual)."
    return 0
  fi
  wait "$pid" 2>/dev/null
  return 0
}
gerar_senha() {
  # 6 palavras de uma lista de 128 + número de 4 dígitos:
  # 128^6 x 9000 ≈ 55 bits, legível para ditar/colar (item 15).
  # O sorteio vem de /dev/urandom (não do $RANDOM, que é um
  # PRNG previsível); 128 é potência de 2, então o módulo não enviesa.
  local palavras=(gato lobo raposa coruja tigre panda falcao urso cervo lontra zebra girafa macaco coelho tartaruga pinguim baleia golfinho polvo caranguejo borboleta abelha formiga aranha cavalo vaca porco galinha pato cisne aguia corvo rio mar lago cachoeira montanha vale floresta deserto praia ilha vulcao geleira nuvem chuva vento trovao relampago estrela lua sol cometa planeta galaxia aurora pedra cristal diamante rubi esmeralda safira perola ouro prata cobre ferro madeira bambu palha algodao linho cafe cacau canela baunilha limao laranja morango banana manga abacaxi uva pera maca pessego ameixa kiwi mel acucar sal pimenta alho cebola tomate cenoura barco trem aviao bicicleta foguete balao ponte farol castelo cabana torre jardim parque praca rua avenida livro mapa chave sino tambor violao piano flauta danca festa jogo sonho viagem tesouro magia arco)
  local sorteio=() i numero=""
  # 6 números de 16 bits p/ as palavras; o número final usa 32 bits
  # com rejeição (sem viés de módulo).
  read -r -a sorteio <<< "$(od -An -tu2 -N12 /dev/urandom 2>/dev/null)"
  if [ "${#sorteio[@]}" -lt 6 ]; then
    # Etapa D (57): sem RNG criptografico nao gera senha fraca
    # previsivel ($RANDOM) p/ expor na internet — falha alto e quem
    # chamou para a ligacao com orientacao.
    return 1
  fi
  while [ -z "$numero" ]; do
    local bruto
    bruto="$(od -An -tu4 -N4 /dev/urandom 2>/dev/null | tr -d ' ')"
    [ -n "$bruto" ] || return 1
    if [ "$bruto" -lt 4294950000 ]; then
      numero="$((1000 + bruto % 9000))"
    fi
  done
  local senha=""
  for i in 0 1 2 3 4 5; do
    senha="${senha}${senha:+-}${palavras[$((sorteio[i] % ${#palavras[@]}))]}"
  done
  printf '%s-%s' "$senha" "$numero"
}

# Porta valida (47): so numero 1-65535. Zeros a esquerda sao
# removidos antes de comparar (03000 = 3000, nunca octal) e numero
# gigante e recusado sem erro de "integer expression" do test.
normalizar_porta() {
  case "$1" in
    ''|*[!0-9]*) return 1 ;;
  esac
  local p="$1"
  while [ "${#p}" -gt 1 ] && [ "${p#0}" != "$p" ]; do p="${p#0}"; done
  [ "${#p}" -le 5 ] || return 1
  [ "$p" -ge 1 ] && [ "$p" -le 65535 ] || return 1
  printf '%s' "$p"
}
validar_porta() {
  normalizar_porta "$1" >/dev/null
}

# Extrai a URL do quick tunnel do log do cloudflared (arquivo no $1 ou stdin).
# Exige palavra-palavra-palavra: ignora o api.trycloudflare.com que aparece
# nas mensagens de erro do cloudflared (não é o link dos amigos).
extrair_url_cloudflared() {
  grep -Eo 'https://[a-z]+(-[a-z]+){2,}\.trycloudflare\.com' "${1:--}" 2>/dev/null | head -n 1
}

# Nome do arquivo oficial do cloudflared para (sistema, arquitetura).
asset_cloudflared() {
  case "$1/$2" in
    Linux/x86_64)            echo "cloudflared-linux-amd64" ;;
    Linux/aarch64|Linux/arm64) echo "cloudflared-linux-arm64" ;;
    Darwin/x86_64)           echo "cloudflared-darwin-amd64.tgz" ;;
    Darwin/arm64)            echo "cloudflared-darwin-arm64.tgz" ;;
    *)                       echo "" ;;
  esac
}

# Versão fixada do cloudflared e SHA-256 oficial de cada arquivo
# (página da release 2026.12.2 em github.com/cloudflare/cloudflared).
CLOUDFLARED_VERSAO="2026.12.2"
sha256_esperado_cloudflared() {
  case "$1" in
    cloudflared-linux-amd64)    echo "758796d8fdea3c095a6899865e50a7a80b99d12d63a6e0e881ac14dcb1da51c2" ;;
    cloudflared-linux-arm64)    echo "4dcab96c353485a9b7f3919c2762f2875560553469460c821a696b6f16e2d947" ;;
    cloudflared-darwin-amd64.tgz) echo "9baf2bba0c2d8e7cf4e78e7a452cd69a045d4c02d4b46e2267d2bb8e5230bbe7" ;;
    cloudflared-darwin-arm64.tgz) echo "fc141a98e7ea45a691b9c5b72fde614b1e5f17bf4ae3e499084a8da6d6595082" ;;
    *) echo "" ;;
  esac
}

# Health de verdade (item 35): corpo do FST, nao qualquer 200.
saude_fst() {
  # --noproxy: health local/link nunca vai pelo proxy do ambiente
  # (http_proxy herdado mandava 127.0.0.1 p/ fora e a conferencia
  # falhava/confirmava pelo caminho errado).
  # Corpo EXATO (pos-2.29.0 item 30): substring passava com
  # outro servico/JSON contendo "status":"ok".
  local corpo
  corpo="$(curl -q -fsS --noproxy '*' --max-time "$2" "$1" 2>/dev/null)" || return 1
  corpo="$(printf '%s' "$corpo" | tr -d '[:space:]')"
  [ "$corpo" = '{"status":"ok"}' ]
}

# URL sem credencial p/ tela/log (pos-2.29.0 item 14): remote
# com usuario:token@ (ou ?token=) nao ecoa o segredo.
mascarar_url() {
  printf '%s' "$1" | sed -E \
    -e 's#(://)[^/@[:space:]]+@#\1***@#g' \
    -e 's#([?&]([Tt]oken|[Aa]ccess_token|[Pp]assword|[Ss]enha|[Ss]ecret|[Kk]ey)=)[^&#[:space:]]+#\1***#g'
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

porta_ocupada() {
  # /dev/tcp pega listener IPv4; ss (quando existe) pega tambem
  # o IPv6-only, que o servidor descobriria so na subida (30).
  (exec 3<>"/dev/tcp/127.0.0.1/$1") 2>/dev/null && return 0
  command -v ss >/dev/null 2>&1 \
    && ss -ltn 2>/dev/null | grep -Eq "[:.]$1[[:space:]]"
}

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

abrir_navegador() {
  # 2.40.4: opt-in igual aos outros lancadores (cliente e o app)
  [ "${FST_ABRIR_NAVEGADOR:-}" = "1" ] || return 0
  if command -v xdg-open >/dev/null 2>&1; then
    xdg-open "$1" >/dev/null 2>&1 || true
  elif command -v open >/dev/null 2>&1; then
    open "$1" >/dev/null 2>&1 || true
  fi
}

sha256_de() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1
  elif command -v shasum >/dev/null 2>&1; then shasum -a 256 "$1" | cut -d' ' -f1
  else echo "(sem sha256sum/shasum neste sistema)"; fi
}

# Baixa o cloudflared oficial de versão fixa para ferramentas/ e
# confere o SHA-256 A CADA USO, sem confiar em marcador (item 10:
# binário+marcador adulterados juntos passavam). Linux: o hash do
# binário é o do asset oficial, conferido direto. macOS: o asset é
# .tgz; o arquivo conferido fica guardado e é RE-EXTRAÍDO a cada
# ligação p/ uma pasta temporária nova — o binário rodado sempre
# veio do arquivo cujo hash acabou de conferir.
# Devolve 0 se o binário conferido está pronto em $BIN_CLOUDFLARED.
BIN_CLOUDFLARED=""
PASTA_CLOUDFLARED_TMP=""
preparar_cloudflared() {
  mkdir -p "$PASTA_FERRAMENTAS"
  # Limpeza de orfaos (29): temporario de ligacao morta a forca
  # nao acumula — mas so o VELHO (>1 dia): apagar todos matava o
  # binario extraido de ligacao concorrente no macOS (item 15).
  find "$PASTA_FERRAMENTAS" -maxdepth 1 \
    \( -name '.cloudflared-bin.*' -o -name '.download-*' \) \
    -mmin +1440 -exec rm -rf {} + 2>/dev/null || true
  # Teto dos logs (item 25): log do tunel tem sufixo unico por
  # ligacao ($$) e nada apagava os antigos — a rotacao por tamanho
  # so olhava o arquivo DESTA ligacao, que nasce vazio. Velho
  # (>7 dias) sai; o desta ligacao e recente e fica.
  find "$PASTA_FERRAMENTAS" -maxdepth 1 \
    \( -name 'cloudflared-*.log' -o -name 'cloudflared-*.log.1' \
       -o -name 'servidor-*.log' -o -name 'fst-vigia-heartbeat-*.txt' \) \
    -mmin +10080 -exec rm -f {} + 2>/dev/null || true
  local asset esperado
  asset="$(asset_cloudflared "$(uname -s)" "$(uname -m)")"
  if [ -z "$asset" ]; then
    echo "[AVISO] Sistema/arquitetura sem cloudflared oficial conhecido: $(uname -s)/$(uname -m)"
    return 1
  fi
  esperado="$(sha256_esperado_cloudflared "$asset")"
  if [ -z "$esperado" ]; then
    echo "[AVISO] Sem SHA-256 oficial conhecido p/ $asset; nao rodo sem conferir."
    return 1
  fi
  case "$asset" in
    *.tgz)
      local arquivo="$PASTA_FERRAMENTAS/cloudflared-$CLOUDFLARED_VERSAO.tgz"
      if [ ! -f "$arquivo" ] || [ "$(sha256_de "$arquivo")" != "$esperado" ]; then
        baixar_cloudflared "$asset" "$esperado" "$arquivo" || return 1
      else
        echo "cloudflared $CLOUDFLARED_VERSAO conferido (SHA-256 do arquivo ok)."
      fi
      local destino
      destino="$(mktemp -d "$PASTA_FERRAMENTAS/.cloudflared-bin.XXXXXX")" || return 1
      if ! tar -xzf "$arquivo" -C "$destino" cloudflared 2>/dev/null; then
        rm -rf "$destino"
        echo "[AVISO] Nao consegui extrair o cloudflared conferido."
        return 1
      fi
      if ! chmod +x "$destino/cloudflared" 2>/dev/null \
         || [ ! -x "$destino/cloudflared" ]; then
        echo "[AVISO] cloudflared extraido nao ficou executavel."
        rm -rf "$destino"
        return 1
      fi
      BIN_CLOUDFLARED="$destino/cloudflared"
      PASTA_CLOUDFLARED_TMP="$destino"
      ;;
    *)
      BIN_CLOUDFLARED="$PASTA_FERRAMENTAS/cloudflared"
      if [ -x "$BIN_CLOUDFLARED" ] \
         && [ "$(sha256_de "$BIN_CLOUDFLARED")" = "$esperado" ]; then
        echo "cloudflared $CLOUDFLARED_VERSAO conferido (SHA-256 ok): reusando $BIN_CLOUDFLARED"
        return 0
      fi
      if [ -e "$BIN_CLOUDFLARED" ]; then
        echo "O cloudflared que ja estava aqui nao conferiu o SHA-256 da"
        echo "versao fixada $CLOUDFLARED_VERSAO: baixando e conferindo de novo..."
      fi
      baixar_cloudflared "$asset" "$esperado" "$BIN_CLOUDFLARED" || return 1
      if ! chmod +x "$BIN_CLOUDFLARED" 2>/dev/null \
         || [ ! -x "$BIN_CLOUDFLARED" ]; then
        echo "[AVISO] cloudflared baixado nao ficou executavel."
        return 1
      fi
      # Re-confere depois de gravar (troca no meio nao roda).
      [ "$(sha256_de "$BIN_CLOUDFLARED")" = "$esperado" ] || {
        echo "[ERRO] cloudflared nao conferiu depois de gravar; nao rodo."
        return 1
      }
      ;;
  esac
  echo "cloudflared $CLOUDFLARED_VERSAO pronto e conferido (SHA-256 ok):"
  env -u FST_SENHA -u FST_DONO_SENHA "$BIN_CLOUDFLARED" --version 2>/dev/null | head -n 1 || true
  return 0
}

# Baixa $1 da origem oficial p/ $3 conferindo o SHA-256 $2 antes de
# gravar no destino (temporario + rename).
baixar_cloudflared() {
  local asset="$1" esperado="$2" destino="$3"
  local url tmp baixado
  url="https://github.com/cloudflare/cloudflared/releases/download/$CLOUDFLARED_VERSAO/$asset"
  echo "Baixando o cloudflared oficial $CLOUDFLARED_VERSAO:"
  echo "  $url"
  tmp="$(mktemp "$PASTA_FERRAMENTAS/.download-$asset.XXXXXX")" || return 1
  # Timeout de download (30): conexao morta nao pendura a ligacao.
  if command -v curl >/dev/null 2>&1; then
    curl -q -fL --progress-bar --connect-timeout 10 \
      --speed-limit 1024 --speed-time 30 --max-time 600 \
      -o "$tmp" "$url" || { rm -f "$tmp"; return 1; }
  elif command -v wget >/dev/null 2>&1; then
    wget --timeout=30 --tries=3 -O "$tmp" "$url" \
      || { rm -f "$tmp"; return 1; }
  else
    echo "[AVISO] Nem curl nem wget encontrados para baixar o cloudflared."
    rm -f "$tmp"
    return 1
  fi
  baixado="$(sha256_de "$tmp")"
  if [ "$baixado" != "$esperado" ]; then
    echo "[ERRO] O cloudflared baixado NAO conferiu o SHA-256 esperado."
    echo "       Esperado: $esperado"
    echo "       Baixado:  $baixado"
    echo "       Apagando o arquivo e NAO rodando o tunel por seguranca."
    rm -f "$tmp"
    return 1
  fi
  if ! mv "$tmp" "$destino"; then
    echo "[ERRO] Nao consegui gravar o cloudflared em $destino"
    echo "       (disco cheio/permissao/binario em uso?). Nao rodo o tunel."
    rm -f "$tmp"
    return 1
  fi
}

# Publica (ou limpa, com $1 vazio) o link-atual.txt no GitHub como
# commit ISOLADO sobre o origin/main (item 8): indice temporario,
# arvore do origin + link novo, commit-tree, push desse commit.
# Nao toca HEAD/indice/arquivos locais: funciona atras, na frente
# ou divergido, nunca leva commit/alteracao local junto e nunca
# envenena o repo (push falho nao deixa commit local p/ tras).
# O arquivo local e sempre gravado (o servidor libera o host exato).
# Git sem as senhas no ambiente (item 13, irmao do cargo/
# cloudflared): hook/credential helper do repo herdava
# FST_SENHA/FST_DONO_SENHA a cada publicar/limpar o link.
git_sem_senha() {
  env -u FST_SENHA -u FST_DONO_SENHA git "$@"
}

publicar_link() {
  local novo_link="${1:-}" esperado="${2:-}"
  # Formato conferido (30): link fora do padrao trycloudflare nao
  # vai p/ o repo que os apps leem.
  if [ -n "$novo_link" ]; then
    # Padrao estrito (item 40), igual ao PUBLICAR-LINK.ps1:
    # palavra-palavra-palavra.trycloudflare.com, nada alem.
    if ! printf '%s' "$novo_link" | grep -Eq \
        '^https://[a-z]+(-[a-z]+){2,}\.trycloudflare\.com$|^https://[a-z0-9-]+\.[a-z]+\.pinggy\.link$|^https://[a-z0-9-]+(\.[a-z0-9-]+)?\.lhr\.life$'; then
      echo "[AVISO] Link fora do padrao esperado; nao publico: $novo_link"
      return 1
    fi
  fi
  # Arquivo local so depois de conferir o publicado (item 8):
  # zerar antes apagava link de outra ligacao quando a limpeza
  # era recusada. Limpar so zera o local se for o desta ligacao.
  # Pos-2.29.0 item 12: falha ao gravar o link LOCAL nao e
  # ignorada. Publicar no GitHub sem gravar o local deixava os
  # apps conectando num host que o servidor NAO liberou (ele
  # libera o host do link-atual.txt local) — sucesso anunciado,
  # ninguem entra. Paridade com o PUBLICAR-LINK.ps1: gravar
  # devolve status e toda falha local vira publicacao falhada
  # (quem chama tenta de novo; o retry do laco principal cobre).
  gravar_local() {
    if [ -n "$novo_link" ]; then
      if ! printf '%s\n' "$novo_link" > link-atual.txt 2>/dev/null; then
        echo "[AVISO] Nao consegui gravar o link-atual.txt local (permissao/disco?); publicacao marcada como falhada."
        return 1
      fi
      # Confere o que ficou gravado (disco cheio no meio etc.).
      local conferido=""
      conferido="$(tr -d '[:space:]' < link-atual.txt 2>/dev/null)"
      if [ "$conferido" != "$novo_link" ]; then
        echo "[AVISO] O link-atual.txt local nao confere com o link; publicacao marcada como falhada."
        return 1
      fi
    else
      local local_atual=""
      [ -f link-atual.txt ] && local_atual="$(tr -d '[:space:]' < link-atual.txt 2>/dev/null)"
      if [ -z "$local_atual" ] || [ "$local_atual" = "$esperado" ]; then
        if ! : > link-atual.txt 2>/dev/null; then
          echo "[AVISO] Nao consegui limpar o link-atual.txt local (permissao/disco?); limpeza marcada como falhada."
          return 1
        fi
      fi
    fi
    return 0
  }
  command -v git >/dev/null 2>&1 || { gravar_local; return 1; }
  [ -d .git ] || { gravar_local; return 1; }
  # Repo conferido (5): origin tem que ser o repo do endpoint do
  # updater (o que os apps consultam), senao publica no vazio.
  local conf_repo origin_repo
  conf_repo=$(sed -n 's|.*github\.com/\([A-Za-z0-9_.-]*/[A-Za-z0-9_.-]*\)/releases/latest/download/latest\.json.*|\1|p' \
    desktop/src-tauri/tauri.conf.json 2>/dev/null | head -n 1)
  if [ -z "$conf_repo" ]; then
    echo "[AVISO] Updater sem repo configurado (rode o PREPARAR-GITHUB); link nao publicado."
    gravar_local
    return 1
  fi
  origin_repo=$(git_sem_senha remote get-url origin 2>/dev/null | sed -E \
    's#^(https://github\.com/|git@github\.com:|ssh://git@github\.com/)##; s#\.git$##; s#/$##')
  if [ "$(printf '%s' "$origin_repo" | tr '[:upper:]' '[:lower:]')" \
       != "$(printf '%s' "$conf_repo" | tr '[:upper:]' '[:lower:]')" ]; then
    echo "[AVISO] Origin ($(mascarar_url "$origin_repo")) nao e o repo dos apps ($conf_repo); link nao publicado."
    gravar_local
    return 1
  fi
  # Pushurl tambem, igual ao PUBLICAR-LINK.ps1: fetch certo +
  # push p/ outro repo publicava onde nenhum app le. --all:
  # com varias pushurls o git empurra p/ TODAS.
  local push_urls push_url push_repo
  push_urls="$(git_sem_senha remote get-url --push --all origin 2>/dev/null)"
  if [ -z "$push_urls" ]; then
    echo "[AVISO] Origin sem URL de push; link nao publicado."
    gravar_local
    return 1
  fi
  while IFS= read -r push_url; do
    [ -n "$push_url" ] || continue
    push_repo=$(printf '%s' "$push_url" | sed -E \
      's#^(https://github\.com/|git@github\.com:|ssh://git@github\.com/)##; s#\.git$##; s#/$##')
    if [ "$(printf '%s' "$push_repo" | tr '[:upper:]' '[:lower:]')" \
         != "$(printf '%s' "$conf_repo" | tr '[:upper:]' '[:lower:]')" ]; then
      echo "[AVISO] URL de push do origin ($(mascarar_url "$push_url")) nao e o repo dos apps ($conf_repo); link nao publicado."
      gravar_local
      return 1
    fi
  done <<EOF
$push_urls
EOF
  local _tentativa
  for _tentativa in 1 2; do
    if ! GIT_TERMINAL_PROMPT=0 GIT_HTTP_LOW_SPEED_LIMIT=1 GIT_HTTP_LOW_SPEED_TIME=20 git_sem_senha fetch -q origin main 2>/dev/null; then
      gravar_local
      echo "[AVISO] Sem contato com o GitHub: link gravado local, nao publicado."
      return 1
    fi
    local atual=""
    if git_sem_senha cat-file -e origin/main:link-atual.txt 2>/dev/null; then
      atual="$(git_sem_senha show origin/main:link-atual.txt 2>/dev/null | tr -d '[:space:]')"
    fi
    if [ "$atual" = "$novo_link" ]; then gravar_local; return $?; fi
    # Limpar so o link DESTA ligacao (5/8): esperado vazio nao
    # apaga link de outra ligacao; quem limpa diz qual e o seu.
    if [ -z "$novo_link" ] && [ -n "$atual" ] \
       && [ "$atual" != "$esperado" ]; then
      echo "Link publicado e de outra ligacao; nao limpo."
      gravar_local
      return $?
    fi
    # Item 12: link NOVO so publica se o local gravar ANTES —
    # publicar sem o host liberado localmente mandava os apps
    # p/ um endereco que o servidor recusa. Falhou local =
    # nao publica e quem chama tenta de novo.
    if [ -n "$novo_link" ] && ! gravar_local; then
      echo "[AVISO] Link NAO publicado: sem gravar o link-atual.txt local o servidor nao libera o host."
      return 1
    fi
    local indice_tmp blob arvore commit
    indice_tmp="$(mktemp "${TMPDIR:-/tmp}/fst-link-index.XXXXXX")" || return 1
    # Item 4: quebra de linha DE VERDADE no blob (antes ia o texto
    # literal "\n" colado no link publicado).
    if [ -n "$novo_link" ]; then
      blob="$(printf '%s\n' "$novo_link" | git_sem_senha hash-object -w --stdin 2>/dev/null)"
    else
      blob="$(printf '' | git_sem_senha hash-object -w --stdin 2>/dev/null)"
    fi
    if [ -z "$blob" ] \
       || ! GIT_INDEX_FILE="$indice_tmp" git_sem_senha read-tree origin/main 2>/dev/null \
       || ! GIT_INDEX_FILE="$indice_tmp" git_sem_senha update-index --add \
            --cacheinfo "100644,$blob,link-atual.txt" 2>/dev/null; then
      rm -f "$indice_tmp"
      gravar_local
      echo "[AVISO] Nao consegui preparar o commit do link; amigos colam na mao."
      return 1
    fi
    arvore="$(GIT_INDEX_FILE="$indice_tmp" git_sem_senha write-tree 2>/dev/null)"
    rm -f "$indice_tmp"
    if [ -z "$arvore" ]; then
      gravar_local
      echo "[AVISO] Nao consegui preparar o commit do link; amigos colam na mao."
      return 1
    fi
    local nome email
    nome="${GIT_AUTHOR_NAME:-$(git_sem_senha config user.name 2>/dev/null || echo 'FST (link)')}"
    email="${GIT_AUTHOR_EMAIL:-$(git_sem_senha config user.email 2>/dev/null || echo 'fst-link@localhost')}"
    commit="$(GIT_AUTHOR_NAME="$nome" GIT_COMMITTER_NAME="${GIT_COMMITTER_NAME:-$nome}" \
      GIT_AUTHOR_EMAIL="$email" GIT_COMMITTER_EMAIL="${GIT_COMMITTER_EMAIL:-$email}" \
      git_sem_senha commit-tree "$arvore" -p origin/main \
        -m "link atual do servidor" 2>/dev/null)"
    if [ -z "$commit" ]; then
      gravar_local
      echo "[AVISO] Nao consegui commitar o link; amigos colam o link na mao."
      return 1
    fi
    if GIT_TERMINAL_PROMPT=0 GIT_HTTP_LOW_SPEED_LIMIT=1 GIT_HTTP_LOW_SPEED_TIME=20 git_sem_senha push -q origin "$commit:main" 2>/dev/null; then
      if ! gravar_local; then
        echo "[AVISO] Link foi p/ o GitHub, mas o local nao gravou: o servidor pode nao liberar o host ate a proxima tentativa."
        return 1
      fi
      if [ -n "$novo_link" ]; then
        echo "Link publicado: quem tem o app conecta sozinho ao abrir."
      else
        echo "Link antigo limpo no GitHub (app dos amigos para de tentar o morto)."
      fi
      return 0
    fi
    # Corrida: origin avancou no meio; refaz sobre o novo uma vez.
  done
  gravar_local
  echo "[AVISO] Nao consegui publicar o link no GitHub - os amigos"
  echo "        com o app vao precisar colar o link na mao desta vez."
  return 1
}

# Limpeza com o MESMO retry do vigia do .bat (PUBLICAR-LINK.ps1
# Limpar-Link-ComRetry): backoff 20s, 40s, 80s... teto 5 min por
# espera, ~15 min no total. Antes o .sh tentava 3x em 8s e uma
# falha de rede um pouco mais longa deixava link morto publicado.
# Compare-e-limpa protege link mais novo no caminho. Aqui nao ha
# vigia escondido, entao a espera e nesta janela: Ctrl+C de novo
# desiste da limpeza (servidor/tunel ja encerrados neste ponto).
limpar_link_com_retry() {
  local esperado="${1:-}" espera=20 prazo restante dormir pid_dormir
  local interrompida=0
  prazo=$(( $(date +%s) + 900 ))
  # INT/TERM/HUP desistem da limpeza (servidor/tunel ja encerrados);
  # sem isto, TERM/HUP herdados do encerrar (trap '') prendiam o
  # terminal fechado por ate 15 min de retry.
  trap 'interrompida=1' INT TERM HUP
  while true; do
    if publicar_link "" "$esperado"; then break; fi
    [ "$interrompida" = "1" ] && break
    restante=$(( prazo - $(date +%s) ))
    [ "$restante" -le 0 ] && break
    dormir="$espera"
    [ "$dormir" -gt "$restante" ] && dormir="$restante"
    echo "[AVISO] Limpeza do link falhou; tentando de novo em ${dormir}s"
    echo "        (ate ~15 min no total; Ctrl+C de novo desiste)."
    # sleep em segundo plano + wait: sinal so p/ este script
    # (kill, fechar terminal) interrompe a espera NA HORA; com
    # sleep em primeiro plano o bash so rodava o trap depois de
    # a espera inteira (ate 5 min) acabar.
    sleep "$dormir" &
    pid_dormir=$!
    wait "$pid_dormir" 2>/dev/null
    kill "$pid_dormir" 2>/dev/null
    [ "$interrompida" = "1" ] && break
    espera=$(( espera * 2 ))
    [ "$espera" -gt 300 ] && espera=300
  done
  trap '' INT TERM HUP
  if [ "$interrompida" = "1" ]; then
    echo "[AVISO] Limpeza interrompida: o link antigo pode seguir"
    echo "        publicado ate a proxima ligacao limpar/trocar."
  fi
  return 0
}

main() {
  echo "=================================================="
  echo "  FST — Discord caseiro v2 · MODO LINK (HTTPS)"
  echo "=================================================="
  echo

  if ! PORTA="$(normalizar_porta "$PORTA")"; then
    echo "[ERRO] FST_PORT invalida (use um numero 1-65535, ex.: 3000)."
    exit 1
  fi
  conferir_trava_ligacao "$PORTA" \
    "FST_PORT=3001 ./iniciar-com-link.sh"
  if ! command -v curl >/dev/null 2>&1; then
    echo "[ERRO] O curl nao foi encontrado (ele confirma o servidor/link)."
    echo "       Instale o curl e rode de novo."
    exit 1
  fi
  if ! command -v cargo >/dev/null 2>&1; then
    echo "[ERRO] O Rust (cargo) não foi encontrado."
    echo "Instale uma única vez em https://rustup.rs e rode este script de novo."
    exit 1
  fi

  if porta_ocupada "$PORTA"; then
    echo "[ERRO] A porta $PORTA já está ocupada — provavelmente já tem um FST"
    echo "       (ou outro programa) aberto. Feche o outro e rode de novo,"
    echo "       ou use outra porta:  FST_PORT=3001 ./iniciar-com-link.sh"
    exit 1
  fi

  # Senha do servidor: exigida neste modo.
  local senha_gerada=0
  if [ -z "${FST_SENHA:-}" ]; then
    if ! FST_SENHA="$(gerar_senha)" || [ -z "$FST_SENHA" ]; then
      echo "[ERRO] Nao consegui gerar senha forte (sem /dev/urandom?)."
      echo "       Defina uma voce mesmo: FST_SENHA='sua-senha-forte' ./iniciar-com-link.sh"
      exit 1
    fi
    senha_gerada=1
  fi
  export FST_SENHA FST_PORT="$PORTA"
  # Modo link: só loopback (item 31); LAN não contorna o túnel.
  export FST_BIND="127.0.0.1"
  unset FST_LAN
  # Trust proxy herdado nunca vale aqui (26): cliente do tunel
  # forjaria X-Forwarded-For e furaria rate-limit/IP.
  if [ -n "${FST_TRUST_PROXY:-}" ]; then
    echo "[AVISO] FST_TRUST_PROXY do ambiente ignorado neste modo (so vale no kit nuvem atras do Caddy)."
  fi
  unset FST_TRUST_PROXY

  # Senha de dono: opcional, nunca gerada sozinha.
  if [ -z "${FST_DONO_SENHA:-}" ]; then
    echo "Senha de DONO (poderes de moderação 👑): não definida — opcional."
    if [ -t 0 ]; then
      local dono_tmp=""
      # Etapa D (57): leitura OCULTA (read -s) — senha de dono nao
      # aparece na tela/print enquanto digita.
      IFS= read -rsp "Quer definir uma agora? Digite (oculto) e Enter (ou só Enter para pular): " dono_tmp || dono_tmp=""
      echo
      # So-espacos digitado = vazio (item 26): passava daqui e
      # o servidor recusava a subida DEPOIS de compilar. Senha
      # com espacos internos/de borda nao e aparada.
      if [ -n "$dono_tmp" ] && [ -z "${dono_tmp//[[:space:]]/}" ]; then
        echo "[AVISO] Senha de dono so tinha espacos; vale como sem dono."
        dono_tmp=""
      fi
      if [ -n "$dono_tmp" ]; then
        FST_DONO_SENHA="$dono_tmp"
        export FST_DONO_SENHA
        echo "Senha de dono definida para esta ligação (não mande para os amigos)."
      else
        echo "Sem dono nesta ligação. Para fixar, defina FST_DONO_SENHA no seu atalho fora do repositório."
      fi
    else
      echo "Para ativar, defina FST_DONO_SENHA no ambiente (fora do repositório)."
    fi
    echo
  fi

  if [ -n "${FST_DONO_SENHA:-}" ] && [ "$FST_DONO_SENHA" = "$FST_SENHA" ]; then
    echo "[ERRO] A senha de dono nao pode ser igual a senha do servidor"
    echo "       (quem tem a dos amigos viraria dono). Escolha outra."
    exit 1
  fi
  # Senha fraca definida na mao (30): link publico na internet;
  # avisa sem ecoar e sem bloquear (a escolha e do dono).
  if [ "$(comprimento_texto "$FST_SENHA")" -lt 12 ]; then
    echo "[AVISO] A senha do servidor tem menos de 12 caracteres e o link fica publico na internet. Considere uma senha longa (ou nao defina FST_SENHA p/ gerar uma forte a cada ligacao)."
  fi
  if [ -n "${FST_DONO_SENHA:-}" ] && [ "$(comprimento_texto "$FST_DONO_SENHA")" -lt 12 ]; then
    echo "[AVISO] A senha de DONO tem menos de 12 caracteres (poderes de moderacao). Considere uma senha longa e diferente da do servidor."
  fi

  echo "Compilando o servidor (na primeira vez demora alguns minutos)..."
  # Cargo SEM as senhas no ambiente (item 13): build script/
  # proc-macro herdava FST_SENHA/FST_DONO_SENHA. O servidor
  # continua recebendo as duas.
  if ! env -u FST_SENHA -u FST_DONO_SENHA cargo build --release --locked; then
    echo "[ERRO] A compilação falhou. Veja as mensagens acima."
    exit 1
  fi

  local pid_servidor="" pid_tunel="" link="" link_publicado=0 encerrando=0
  # Link da ligacao anterior (item 8): guardado p/ limpar o
  # PUBLICADO (compare-e-limpa) se esta ligacao morrer na subida
  # — antes o servidor morria, o script saia e o link velho
  # ficava publicado apontando p/ nada.
  local link_anterior=""
  [ -f link-atual.txt ] && link_anterior="$(tr -d '[:space:]' < link-atual.txt)"
  # Link anterior so vale no formato de tunel conhecido (item
  # 27, irmao do .bat): arquivo editado/adulterado nao vira
  # esperado de limpeza nem endereco anunciado.
  if [ -n "$link_anterior" ] && ! printf '%s' "$link_anterior" | grep -Eq \
      '^https://[a-z]+(-[a-z]+){2,}\.trycloudflare\.com$|^https://[a-z0-9-]+\.(ngrok-free\.app|ngrok\.app|ngrok\.io)$|^https://[a-z0-9-]+\.[a-z]+\.pinggy\.link$|^https://[a-z0-9-]+(\.[a-z0-9-]+)?\.lhr\.life$'; then
    echo "[AVISO] link-atual.txt nao tinha um link de tunel valido; ignorando o link anterior."
    link_anterior=""
  fi
  # Link velho nao vale nesta ligacao (56): limpa o arquivo local ja
  # (o servidor nao libera host antigo); o publicado e trocado/limpo
  # quando o tunel sobe ou falha.
  # Item 12: nao conseguir limpar/gravar o local e erro alto —
  # seguir anunciava link com host nao liberado (ou host velho
  # liberado) sem ninguem saber.
  if ! : > link-atual.txt 2>/dev/null; then
    echo "[ERRO] Nao consegui gravar o link-atual.txt nesta pasta"
    echo "       (permissao/disco?). Sem ele o servidor nao libera"
    echo "       o host do link. Corrija e rode de novo."
    exit 1
  fi
  encerrar() {
    # Segundo Ctrl+C durante a limpeza e ignorado (46): nao orfana
    # servidor/tunel nem deixa link velho publicado.
    [ "$encerrando" = "1" ] && return 0
    encerrando=1
    trap '' INT TERM HUP
    echo
    echo "Encerrando servidor e túnel..."
    # Mata PRIMEIRO, limpa o link depois (46): publicar antes
    # deixava janela com link limpo e servidor ainda no ar, e um
    # segundo sinal no meio orfanava os filhos.
    [ -n "$pid_tunel" ] && kill "$pid_tunel" 2>/dev/null
    [ -n "$pid_servidor" ] && kill "$pid_servidor" 2>/dev/null
    local _espera
    for _espera in 1 2 3 4 5; do
      { [ -z "$pid_tunel" ] || ! kill -0 "$pid_tunel" 2>/dev/null; } \
        && { [ -z "$pid_servidor" ] || ! kill -0 "$pid_servidor" 2>/dev/null; } \
        && break
      sleep 1
    done
    [ -n "$pid_tunel" ] && kill -9 "$pid_tunel" 2>/dev/null
    [ -n "$pid_servidor" ] && kill -9 "$pid_servidor" 2>/dev/null
    # Wait com prazo (item 26): nem apos kill -9 um processo preso
    # pode segurar a limpeza do link abaixo.
    local _pid
    for _pid in "$pid_tunel" "$pid_servidor"; do
      [ -n "$_pid" ] || continue
      for _espera in 1 2; do
        kill -0 "$_pid" 2>/dev/null || break
        sleep 1
      done
      if kill -0 "$_pid" 2>/dev/null; then
        echo "[AVISO] Processo $_pid nao encerrou nem com kill -9; seguindo p/ limpar o link."
      else
        wait "$_pid" 2>/dev/null
      fi
    done
    if [ "$link_publicado" = "1" ] || [ -n "$link" ] \
       || [ -n "$link_anterior" ]; then
      # Limpar com o retry do vigia do .bat (~15 min, backoff):
      # falha de rede nao deixa link morto publicado;
      # compare-e-limpa protege link mais novo.
      local esperado_limpeza="${link:-$link_anterior}"
      limpar_link_com_retry "$esperado_limpeza"
    else
      : > link-atual.txt 2>/dev/null \
        || echo "[AVISO] Nao consegui limpar o link-atual.txt local."
    fi
    # Pasta temporaria do cloudflared (macOS) nao acumula a cada ligacao.
    [ -n "$PASTA_CLOUDFLARED_TMP" ] && rm -rf "$PASTA_CLOUDFLARED_TMP"
    echo "FST encerrado. O link parou de funcionar."
    exit 0
  }
  trap encerrar INT TERM HUP

  ./target/release/fst &
  pid_servidor=$!

  # Espera o servidor responder (ou morrer, ex.: porta tomada na
  # corrida). Etapa D (64): so anuncia "no ar" com /api/health ok;
  # estourar o prazo e erro, nao anuncio no escuro.
  local i saude_ok=0
  for i in $(seq 1 60); do
    if ! kill -0 "$pid_servidor" 2>/dev/null; then
      echo "[ERRO] O servidor fechou ao iniciar (porta $PORTA ocupada?)."
      echo "       Feche o outro programa ou use FST_PORT=3001."
      # Limpeza com retry (11): tentativa unica com a rede fora
      # deixava o link anterior morto publicado.
      [ -n "$link_anterior" ] && limpar_link_com_retry "$link_anterior"
      exit 1
    fi
    if saude_fst "http://127.0.0.1:$PORTA/api/health" 2; then
      saude_ok=1
      break
    fi
    sleep 1
  done
  if [ "$saude_ok" != "1" ]; then
    echo "[ERRO] O servidor nao respondeu em http://127.0.0.1:$PORTA em 60s."
    encerrar_pid "$pid_servidor"
    [ -n "$link_anterior" ] && limpar_link_com_retry "$link_anterior"
    exit 1
  fi
  echo "Servidor no ar em http://localhost:$PORTA (para você, confirmado)."

  if preparar_cloudflared; then
    # Log do tunel com teto (30): anterior grande vira .1 (um so),
    # nao cresce p/ sempre entre ligacoes.
    if [ -f "$LOG_TUNEL" ]; then
      tamanho_log=$(wc -c < "$LOG_TUNEL" 2>/dev/null || echo 0)
      [ "$tamanho_log" -gt 5242880 ] 2>/dev/null \
        && mv -f "$LOG_TUNEL" "$LOG_TUNEL.1" 2>/dev/null
    fi
    : > "$LOG_TUNEL"
    # 127.0.0.1, nao localhost (30): servidor escuta so IPv4
    # loopback e localhost pode resolver ::1 primeiro.
    # Tunel SEM as senhas no ambiente (item 13).
    env -u FST_SENHA -u FST_DONO_SENHA "$BIN_CLOUDFLARED" tunnel --url "http://127.0.0.1:$PORTA" --no-autoupdate \
      >>"$LOG_TUNEL" 2>&1 &
    pid_tunel=$!
    echo "Abrindo o túnel HTTPS (pode levar alguns segundos)..."
    for i in $(seq 1 45); do
      link="$(extrair_url_cloudflared "$LOG_TUNEL")"
      [ -n "$link" ] && break
      kill -0 "$pid_tunel" 2>/dev/null || break
      sleep 1
    done
  fi

  # Confirma o link por fora antes de anunciar (64) e publica/limpa
  # o link-atual.txt (56): tunel que falhou nao deixa link velho
  # publicado apontando p/ servidor morto.
  local link_confirmado=0
  if [ -n "$link" ]; then
    local link_ok=0
    for i in $(seq 1 15); do
      if saude_fst "$link/api/health" 3; then
        link_ok=1
        break
      fi
      sleep 1
    done
    [ "$link_ok" = "1" ] && link_confirmado=1
    if [ "$link_ok" != "1" ]; then
      echo "[AVISO] Link gerado, mas ainda nao confirmou por fora ($link)."
      echo "        Pode ser propagacao do tunel; teste em instantes."
    fi
    if publicar_link "$link"; then link_publicado=1; fi
  else
    # Tunel falhou: limpa o link da ligacao anterior (so ele —
    # esperado vazio nao apaga link de outra ligacao, item 8).
    if [ -z "$link_anterior" ] || publicar_link "" "$link_anterior"; then
      link_publicado=1
    fi
  fi

  echo
  echo "=================================================="
  if [ -n "$link" ]; then
    echo "  MANDE PARA OS AMIGOS:"
    echo
    echo "  Link:  $link"
    if [ "$senha_gerada" = "1" ]; then
      echo "  Senha: $FST_SENHA"
    else
      echo "  Senha: a que você definiu em FST_SENHA"
    fi
    echo
    echo "  Eles só abrem o link no navegador e digitam a senha."
    echo "  O link MUDA a cada vez que você ligar neste modo."
  else
    echo "  [AVISO] Não consegui abrir o túnel HTTPS (sem internet,"
    echo "  download do cloudflared falhou ou a Cloudflare não respondeu)."
    echo "  O servidor LOCAL continua no ar para você:"
    echo "    http://localhost:$PORTA"
    if [ "$senha_gerada" = "1" ]; then
      echo "  Senha gerada para esta ligação: $FST_SENHA"
    fi
    echo "  Confira sua internet e rode o script de novo para o link."
    echo "  Detalhes do túnel em: $LOG_TUNEL"
  fi
  echo "=================================================="
  echo "Deixe este terminal ABERTO. Encerrar tudo: Ctrl+C."
  echo

  abrir_navegador "http://localhost:$PORTA"

  # Supervisiona: se o servidor morrer, encerra o túnel junto; se só o
  # túnel cair, avisa e mantém o servidor local no ar.
  local tunel_avisado=0 link_retry=0
  local link_saude_n=0 link_morto_n=0 link_morto_avisado=0
  while kill -0 "$pid_servidor" 2>/dev/null; do
    if [ -n "$pid_tunel" ] && ! kill -0 "$pid_tunel" 2>/dev/null \
       && [ "$tunel_avisado" = "0" ]; then
      tunel_avisado=1
      echo "[AVISO] O túnel caiu — o link parou, mas o servidor local"
      echo "        continua em http://localhost:$PORTA. Ctrl+C encerra."
      if publicar_link "" "$link"; then
        link_publicado=1
        link=""
      else
        # Limpeza falhou (rede fora): marca NAO publicado p/ o
        # retry de ~30s abaixo repetir ate limpar (item 6);
        # sem isto o link morto ficava publicado a sessao toda.
        link_publicado=0
        link_retry=0
      fi
    fi
    # Link morto com o processo vivo (pos-2.30.1 item 18,
    # irmao do .bat): aqui o PID do tunel e sempre conhecido e
    # a morte dele ja limpa o link acima; processo vivo sem
    # responder o health pode estar reconectando, entao so
    # avisa uma vez por episodio (3 falhas se ja confirmou, 6
    # se nunca) sem limpar o endereco que volta sozinho.
    if [ -n "$link" ] && [ "$tunel_avisado" = "0" ]; then
      link_saude_n=$((link_saude_n + 1))
      if [ "$link_saude_n" -ge 15 ]; then
        link_saude_n=0
        if saude_fst "$link/api/health" 3; then
          link_morto_n=0
          link_morto_avisado=0
          link_confirmado=1
        else
          link_morto_n=$((link_morto_n + 1))
          local limite_morto=6
          [ "$link_confirmado" = "1" ] && limite_morto=3
          if [ "$link_morto_n" -ge "$limite_morto" ] \
             && [ "$link_morto_avisado" = "0" ]; then
            link_morto_avisado=1
            echo "[AVISO] O link nao responde ha varias conferencias, mas o"
            echo "        processo do tunel segue vivo (pode estar"
            echo "        reconectando). Servidor local continua em"
            echo "        http://localhost:$PORTA."
          fi
          [ "$link_morto_n" -ge "$limite_morto" ] && link_morto_n=0
        fi
      fi
    fi
    # Publicar/limpar que falhou tenta de novo a cada ~30s (6):
    # falha de rede nao vira link velho/morto p/ sempre.
    if [ "$link_publicado" = "0" ]; then
      link_retry=$((link_retry + 1))
      if [ "$link_retry" -ge 15 ]; then
        link_retry=0
        if [ "$tunel_avisado" = "1" ] || [ -z "$link" ]; then
          if publicar_link "" "${link:-$link_anterior}"; then
            link_publicado=1; link=""
          fi
        elif publicar_link "$link"; then
          link_publicado=1
        fi
      fi
    fi
    sleep 2
  done
  echo "[ERRO] O servidor encerrou. Fechando o túnel também."
  trap '' INT TERM HUP
  encerrar_pid "$pid_tunel"
  # Servidor morto nao deixa link velho publicado (9), com o
  # mesmo retry do vigia do .bat (~15 min, backoff). Esperado e
  # o link desta ligacao ou, se o tunel ja caiu e a limpeza do
  # anterior ainda nao valeu, o anterior (11): esperado vazio
  # nao limpa nada e o link morto ficava publicado.
  if [ -n "$link" ] || [ -n "$link_anterior" ]; then
    limpar_link_com_retry "${link:-$link_anterior}"
  fi
  [ -n "$PASTA_CLOUDFLARED_TMP" ] && rm -rf "$PASTA_CLOUDFLARED_TMP"
  exit 1
}

if [ "${BASH_SOURCE[0]:-$0}" = "$0" ]; then
  main "$@"
fi
