# syntax=docker/dockerfile:1

FROM rust:1-slim-bookworm AS builder

WORKDIR /src
COPY . .

RUN cargo build --release --workspace --bin peeso-cli && \
    mkdir -p /out/base && \
    /src/target/release/peeso-cli compile-base \
      --seed /src/data/common_sense_seed.toml \
      --out /out/base/common_sense.hdc && \
    /src/target/release/peeso-cli compile-lod \
      --catalog /src/lod_bootstrap/lod-data.json \
      --rdf-dir /src/lod_bootstrap/rdf \
      --out /out/base/lod_base.hdc \
      --max-nodes 1000000

FROM debian:bookworm-slim AS runtime

RUN useradd --create-home --shell /bin/bash --uid 10001 peeso && \
    mkdir -p /app/base /app/data /data && \
    chown -R peeso:peeso /app /data

COPY --from=builder /src/target/release/peeso-cli /usr/local/bin/peeso-cli
COPY --from=builder /out/base/ /app/base/
COPY --from=builder /src/data/common_sense_seed.toml /app/data/common_sense_seed.toml
COPY docker/docker-entrypoint.sh /usr/local/bin/docker-entrypoint.sh

RUN chmod +x /usr/local/bin/docker-entrypoint.sh

USER peeso
WORKDIR /app
VOLUME ["/data"]

ENV PEESO_BASE=/app/base/common_sense.hdc \
    PEESO_LOD=/app/base/lod_base.hdc \
    PEESO_PERSONAL=/data/personal.hdc \
    PEESO_SEED=/app/data/common_sense_seed.toml \
    PEESO_TRACE=0

LABEL org.opencontainers.image.title="peesoML" \
      org.opencontainers.image.description="Private, brain-inspired 3-tier HDC+SNN local AI engine" \
      org.opencontainers.image.source="https://github.com/jimnpe/peesoML"

ENTRYPOINT ["/usr/local/bin/docker-entrypoint.sh"]
