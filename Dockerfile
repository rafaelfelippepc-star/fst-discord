FROM rust:1-slim AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY web ./web
RUN cargo build --release

FROM debian:bookworm-slim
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
CMD ["fst"]
