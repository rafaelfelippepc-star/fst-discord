#!/usr/bin/env bash
# FST — Discord caseiro v2 · MODO LINK (Linux/macOS)
#
# Sobe o servidor FST + um túnel HTTPS da Cloudflare (cloudflared, quick
# tunnel, sem conta) e mostra o link https pronto para mandar aos amigos,
# junto da senha do servidor. Ctrl+C encerra servidor e túnel juntos.
#
# Senha: neste modo ela é EXIGIDA. Se FST_SENHA não estiver definida, uma
# senha forte e legível (4 palavras de uma lista de 128 + número de 4
# dígitos, sorteados de /dev/urandom) é gerada só para esta ligação e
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
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"

PORTA="${FST_PORT:-3000}"
PASTA_FERRAMENTAS="ferramentas"
LOG_TUNEL="$PASTA_FERRAMENTAS/cloudflared.log"

# --- funções puras (testáveis: source neste arquivo não roda o main) --------
gerar_senha() {
  # 4 palavras de uma lista de 128 + número de 4 dígitos:
  # 128^4 x 9000 ≈ 2,4 trilhões de combinações (~41 bits), legível para
  # ditar/colar. O sorteio vem de /dev/urandom (não do $RANDOM, que é um
  # PRNG previsível); 128 é potência de 2, então o módulo não enviesa.
  local palavras=(gato lobo raposa coruja tigre panda falcao urso cervo lontra zebra girafa macaco coelho tartaruga pinguim baleia golfinho polvo caranguejo borboleta abelha formiga aranha cavalo vaca porco galinha pato cisne aguia corvo rio mar lago cachoeira montanha vale floresta deserto praia ilha vulcao geleira nuvem chuva vento trovao relampago estrela lua sol cometa planeta galaxia aurora pedra cristal diamante rubi esmeralda safira perola ouro prata cobre ferro madeira bambu palha algodao linho cafe cacau canela baunilha limao laranja morango banana manga abacaxi uva pera maca pessego ameixa kiwi mel acucar sal pimenta alho cebola tomate cenoura barco trem aviao bicicleta foguete balao ponte farol castelo cabana torre jardim parque praca rua avenida livro mapa chave sino tambor violao piano flauta danca festa jogo sonho viagem tesouro magia arco)
  local sorteio=() i
  # 5 números de 16 bits: 4 para as palavras, 1 para o número final.
  read -r -a sorteio <<< "$(od -An -tu2 -N10 /dev/urandom 2>/dev/null)"
  if [ "${#sorteio[@]}" -lt 5 ]; then
    # Sem /dev/urandom legível (não deveria acontecer): cai para o
    # $RANDOM só para não travar a ligação, mantendo o formato forte.
    sorteio=($RANDOM $RANDOM $RANDOM $RANDOM $RANDOM)
  fi
  local senha=""
  for i in 0 1 2 3; do
    senha="${senha}${senha:+-}${palavras[$((sorteio[i] % ${#palavras[@]}))]}"
  done
  printf '%s-%s' "$senha" "$((1000 + sorteio[4] % 9000))"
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

porta_ocupada() {
  (exec 3<>"/dev/tcp/127.0.0.1/$1") 2>/dev/null
}

abrir_navegador() {
  [ "${FST_LINK_SEM_NAVEGADOR:-}" = "1" ] && return 0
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
# confere o SHA-256 antes de qualquer execução. O marcador
# ferramentas/.cloudflared-conferido guarda "versão hash" do que foi
# conferido: binário sem marcador (versão antiga/"latest") é
# rebaixado e conferido; se o download ou a conferência falhar, nada
# roda sem conferência e o servidor local sobe mesmo assim.
# Devolve 0 se o binário conferido está pronto em $BIN_CLOUDFLARED.
BIN_CLOUDFLARED=""
preparar_cloudflared() {
  mkdir -p "$PASTA_FERRAMENTAS"
  BIN_CLOUDFLARED="$PASTA_FERRAMENTAS/cloudflared"
  local asset esperado marcador
  asset="$(asset_cloudflared "$(uname -s)" "$(uname -m)")"
  if [ -z "$asset" ]; then
    echo "[AVISO] Sistema/arquitetura sem cloudflared oficial conhecido: $(uname -s)/$(uname -m)"
    return 1
  fi
  esperado="$(sha256_esperado_cloudflared "$asset")"
  marcador="$PASTA_FERRAMENTAS/.cloudflared-conferido"
  if [ -x "$BIN_CLOUDFLARED" ] && [ -f "$marcador" ] \
     && [ "$(cat "$marcador" 2>/dev/null)" = "$CLOUDFLARED_VERSAO $esperado" ]; then
    echo "cloudflared $CLOUDFLARED_VERSAO conferido (SHA-256 ok): reusando $BIN_CLOUDFLARED"
    return 0
  fi
  if [ -x "$BIN_CLOUDFLARED" ]; then
    echo "O cloudflared que já estava aqui não é a versão fixada $CLOUDFLARED_VERSAO"
    echo "(ou não foi conferido): baixando a versão fixada e conferindo..."
  fi
  local url tmp baixado
  url="https://github.com/cloudflare/cloudflared/releases/download/$CLOUDFLARED_VERSAO/$asset"
  echo "Baixando o cloudflared oficial $CLOUDFLARED_VERSAO:"
  echo "  $url"
  tmp="$PASTA_FERRAMENTAS/.download-$asset"
  rm -f "$tmp"
  if command -v curl >/dev/null 2>&1; then
    curl -fL --progress-bar -o "$tmp" "$url" || { rm -f "$tmp"; return 1; }
  elif command -v wget >/dev/null 2>&1; then
    wget -O "$tmp" "$url" || { rm -f "$tmp"; return 1; }
  else
    echo "[AVISO] Nem curl nem wget encontrados para baixar o cloudflared."
    return 1
  fi
  baixado="$(sha256_de "$tmp")"
  if [ -z "$esperado" ] || [ "$baixado" != "$esperado" ]; then
    echo "[ERRO] O cloudflared baixado NÃO conferiu o SHA-256 esperado."
    echo "       Esperado: $esperado"
    echo "       Baixado:  $baixado"
    echo "       Apagando o arquivo e NÃO rodando o túnel por segurança."
    rm -f "$tmp"
    return 1
  fi
  case "$asset" in
    *.tgz)
      tar -xzf "$tmp" -C "$PASTA_FERRAMENTAS" cloudflared 2>/dev/null \
        || tar -xzf "$tmp" -C "$PASTA_FERRAMENTAS" || { rm -f "$tmp"; return 1; }
      rm -f "$tmp"
      ;;
    *)
      mv "$tmp" "$BIN_CLOUDFLARED"
      ;;
  esac
  chmod +x "$BIN_CLOUDFLARED" 2>/dev/null || true
  if [ ! -x "$BIN_CLOUDFLARED" ]; then
    echo "[AVISO] O cloudflared baixado não ficou executável."
    return 1
  fi
  printf '%s %s\n' "$CLOUDFLARED_VERSAO" "$esperado" > "$marcador"
  echo "cloudflared $CLOUDFLARED_VERSAO baixado e conferido (SHA-256 ok):"
  "$BIN_CLOUDFLARED" --version 2>/dev/null | head -n 1 || true
  return 0
}

main() {
  echo "=================================================="
  echo "  FST — Discord caseiro v2 · MODO LINK (HTTPS)"
  echo "=================================================="
  echo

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
    FST_SENHA="$(gerar_senha)"
    senha_gerada=1
  fi
  export FST_SENHA FST_PORT="$PORTA"
  # Modo link: só loopback (item 31); LAN não contorna o túnel.
  export FST_BIND="127.0.0.1"
  unset FST_LAN

  # Senha de dono: opcional, nunca gerada sozinha.
  if [ -z "${FST_DONO_SENHA:-}" ]; then
    echo "Senha de DONO (poderes de moderação 👑): não definida — opcional."
    if [ -t 0 ]; then
      local dono_tmp=""
      read -r -p "Quer definir uma agora? Digite e Enter (ou só Enter para pular): " dono_tmp || dono_tmp=""
      if [ -n "$dono_tmp" ]; then
        FST_DONO_SENHA="$dono_tmp"
        export FST_DONO_SENHA
        echo "Senha de dono definida para esta ligação (não mande para os amigos)."
      else
        echo "Sem dono nesta ligação. Para fixar: FST_DONO_SENHA=suasenha ./iniciar-com-link.sh"
      fi
    else
      echo "Para ativar: FST_DONO_SENHA=suasenha ./iniciar-com-link.sh"
    fi
    echo
  fi

  echo "Compilando o servidor (na primeira vez demora alguns minutos)..."
  if ! cargo build --release; then
    echo "[ERRO] A compilação falhou. Veja as mensagens acima."
    exit 1
  fi

  local pid_servidor="" pid_tunel="" link=""
  encerrar() {
    trap - INT TERM EXIT
    echo
    echo "Encerrando servidor e túnel..."
    [ -n "$pid_tunel" ] && kill "$pid_tunel" 2>/dev/null
    [ -n "$pid_servidor" ] && kill "$pid_servidor" 2>/dev/null
    [ -n "$pid_tunel" ] && wait "$pid_tunel" 2>/dev/null
    [ -n "$pid_servidor" ] && wait "$pid_servidor" 2>/dev/null
    echo "FST encerrado. O link parou de funcionar."
    exit 0
  }
  trap encerrar INT TERM

  ./target/release/fst &
  pid_servidor=$!

  # Espera o servidor responder (ou morrer, ex.: porta tomada na corrida).
  local i
  for i in $(seq 1 60); do
    if ! kill -0 "$pid_servidor" 2>/dev/null; then
      echo "[ERRO] O servidor fechou ao iniciar (porta $PORTA ocupada?)."
      echo "       Feche o outro programa ou use FST_PORT=3001."
      exit 1
    fi
    if curl -s -o /dev/null "http://localhost:$PORTA/" 2>/dev/null; then break; fi
    sleep 1
  done
  echo "Servidor no ar em http://localhost:$PORTA (para você)."

  if preparar_cloudflared; then
    : > "$LOG_TUNEL"
    "$BIN_CLOUDFLARED" tunnel --url "http://localhost:$PORTA" --no-autoupdate \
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
  local tunel_avisado=0
  while kill -0 "$pid_servidor" 2>/dev/null; do
    if [ -n "$pid_tunel" ] && ! kill -0 "$pid_tunel" 2>/dev/null \
       && [ "$tunel_avisado" = "0" ]; then
      tunel_avisado=1
      echo "[AVISO] O túnel caiu — o link parou, mas o servidor local"
      echo "        continua em http://localhost:$PORTA. Ctrl+C encerra."
    fi
    sleep 2
  done
  echo "[ERRO] O servidor encerrou. Fechando o túnel também."
  [ -n "$pid_tunel" ] && kill "$pid_tunel" 2>/dev/null
  exit 1
}

if [ "${BASH_SOURCE[0]:-$0}" = "$0" ]; then
  main "$@"
fi
