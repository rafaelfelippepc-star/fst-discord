# Etapa D (60): imagens PINADAS (nada de tag flutuante) e build
# --locked (Cargo.lock manda; lock desatualizado = erro, nao surpresa).
# Atualizar = trocar as versoes aqui de proposito e testar.
FROM rust:1.100.1-slim AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY web ./web
RUN cargo build --release --locked

FROM debian:13-slim
# curl + ca-certificates sao OBRIGATORIOS na imagem final: o servidor
# chama o curl do sistema para push, previa de link e titulo do
# YouTube. Sem eles essas funcoes falham em silencio (item 52).
RUN apt-get update \
 && apt-get install -y --no-install-recommends curl ca-certificates \
 && rm -rf /var/lib/apt/lists/*
RUN useradd -m fst && mkdir -p /dados/uploads && chown -R fst /dados
COPY --from=build /app/target/release/fst /usr/local/bin/fst
USER fst
ENV FST_PORT=3000 FST_DATA_FILE=/dados/data.json FST_UPLOADS_DIR=/dados/uploads
VOLUME /dados
EXPOSE 3000
# Healthcheck da imagem (o compose tambem define o dele)
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 \
  CMD curl -fsS http://127.0.0.1:3000/api/health || exit 1
CMD ["fst"]
