# Imagens pinadas por TAG+DIGEST (52: tag pode ser republicada;
# digest nao) e build
# --locked (Cargo.lock manda; lock desatualizado = erro, nao surpresa).
# Atualizar = trocar as versoes aqui de proposito e testar.
FROM rust:1.100.1-slim@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819 AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY web ./web
# Cache mounts do BuildKit (35): registry/target sobrevivem entre
# builds na mesma maquina sem entrar na imagem. O binario sai do
# cache p/ /app/fst-bin no MESMO RUN (cache mount nao aparece no
# COPY --from). Strip+LTO fino so no Docker (binario menor/rapido
# sem penalizar o build local do Windows); incremental desligado.
# Cache com id proprio do projeto + locked no target (item 43):
# id generico compartilhava o cache com outro build na mesma
# maquina e builds simultaneos disputavam o mesmo target.
RUN --mount=type=cache,id=fst-discord-v2-cargo-registry,target=/usr/local/cargo/registry \
    --mount=type=cache,id=fst-discord-v2-cargo-target,target=/app/target,sharing=locked \
    CARGO_INCREMENTAL=0 \
    CARGO_PROFILE_RELEASE_STRIP=true \
    CARGO_PROFILE_RELEASE_LTO=thin \
    cargo build --release --locked \
 && cp target/release/fst /app/fst-bin

FROM debian:13-slim@sha256:faa19aad47c2bab02ff384beff2e98af8a452d6a089015a639b502e123d48979
# curl + ca-certificates sao OBRIGATORIOS na imagem final: o servidor
# chama o curl do sistema para push, previa de link e titulo do
# YouTube. Sem eles essas funcoes falham em silencio (item 52).
# Pacotes pinados por familia (pos-2.21.2 item 30; 35): se o
# Debian trocar a familia do curl, o build PARA aqui de proposito
# (nada de fallback silencioso desfazendo o pino): atualizar =
# trocar familia+base juntos, testar, commitar. Nada de versao
# flutuando livre a cada build; ponto de seguranca do Debian 13
# dentro da familia entra, troca de familia e deliberada junto
# com a imagem base. Timeout/retry p/ download nao pendurar.
RUN DEBIAN_FRONTEND=noninteractive apt-get \
      -o Acquire::http::Timeout=30 \
      -o Acquire::https::Timeout=30 -o Acquire::Retries=3 \
      -o DPkg::Lock::Timeout=60 update \
 && DEBIAN_FRONTEND=noninteractive apt-get \
      -o Acquire::http::Timeout=30 \
      -o Acquire::https::Timeout=30 -o Acquire::Retries=3 \
      -o DPkg::Lock::Timeout=60 \
      install -y --no-install-recommends \
      'curl=8.14.1-*' 'ca-certificates=202*' \
 && rm -rf /var/lib/apt/lists/*
RUN useradd -m fst && mkdir -p /dados/uploads && chown -R fst /dados
COPY --from=build /app/fst-bin /usr/local/bin/fst
USER fst
ENV FST_PORT=3000 FST_DATA_FILE=/dados/data.json FST_UPLOADS_DIR=/dados/uploads
VOLUME /dados
# EXPOSE acompanha o FST_PORT da imagem (item 38); e so metadado:
# trocar FST_PORT no compose/.env muda a porta real e o
# healthcheck, nao este numero.
EXPOSE ${FST_PORT}
# Healthcheck da imagem (o compose tambem define o dele), forma
# exec CMD ["sh","-c",...] — nunca forma shell solta.
# Corpo EXATO conferido (item 35/30): qualquer 200/substring
# nao prova o FST.
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
  CMD ["sh", "-c", "test \"$(curl -q -fsS --noproxy '*' http://127.0.0.1:${FST_PORT:-3000}/api/health | tr -d '[:space:]')\" = '{\"status\":\"ok\"}'"]
CMD ["fst"]
