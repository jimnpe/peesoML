# syntax=docker/dockerfile:1.7
#
# peesoML image: the binaries and the small source files the first run builds the knowledge
# images from. No knowledge image (.hdc) and no personal data is ever baked in: they live in
# volumes (/data/base, /data/users, /data/config, /data/logs).
#
#   docker buildx build -f docker/Dockerfile --platform linux/amd64,linux/arm64 \
#     --build-arg VERSION=0.2.0 -t ghcr.io/jimnpe/peesoml:0.2.0 .

# ---- builder: runs on the build machine's own platform and cross-compiles --------------------
FROM --platform=$BUILDPLATFORM rust:1-slim-trixie AS builder
ARG TARGETARCH
# Portable CPU baselines only (x86-64-v2 / generic aarch64, from .cargo/config.toml); faster
# paths are picked at runtime. Never target-cpu=native.
RUN set -eu; \
    case "$TARGETARCH" in \
      amd64) triple=x86_64-unknown-linux-gnu;  pkgs="gcc-x86-64-linux-gnu libc6-dev-amd64-cross" ;; \
      arm64) triple=aarch64-unknown-linux-gnu; pkgs="gcc-aarch64-linux-gnu libc6-dev-arm64-cross" ;; \
      *) echo "unsupported TARGETARCH $TARGETARCH" >&2; exit 1 ;; \
    esac; \
    echo "$triple" > /triple; \
    apt-get update; apt-get install -y --no-install-recommends $pkgs; rm -rf /var/lib/apt/lists/*; \
    rustup target add "$triple"
ENV CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc \
    CC_x86_64_unknown_linux_gnu=x86_64-linux-gnu-gcc \
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
    CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/src/target,id=peeso-target-${TARGETARCH} \
    set -eu; triple=$(cat /triple); \
    cargo build --release --locked --target "$triple" -p peeso-cli -p wonder -p peeso-membrane; \
    mkdir -p /out; cp "target/$triple/release/peeso-cli" "target/$triple/release/wonder" "target/$triple/release/peeso-membrane" /out/

# ---- runtime ---------------------------------------------------------------------------------
FROM debian:trixie-slim AS runtime
ARG VERSION=dev
ARG REVISION=unknown
# smartmontools: `peeso-cli watch drives` runs smartctl (read-only). tini: a proper PID 1.
# ca-certificates + curl (+ unzip): online search over HTTPS and the optional downloads. libcap2-bin only to set smartctl's capability.
RUN set -eu; apt-get update; \
    apt-get install -y --no-install-recommends smartmontools ca-certificates curl unzip tini libcap2-bin; \
    setcap cap_sys_rawio+ep /usr/sbin/smartctl; \
    apt-get purge -y libcap2-bin; apt-get autoremove -y; rm -rf /var/lib/apt/lists/*; \
    useradd --uid 10001 --user-group --home-dir /data --no-create-home --shell /usr/sbin/nologin peeso; \
    mkdir -p /data/base /data/users /data/config /data/logs; chown -R peeso:peeso /data
COPY --from=builder /out/peeso-cli /out/wonder /out/peeso-membrane /usr/local/bin/
# Sources the first run builds /data/base from (text, not compiled images), plus answer templates.
COPY data/common_sense_seed.toml data/answer.lang /opt/peeso/share/data/
COPY packs/ /opt/peeso/share/packs/
COPY lod_bootstrap/ /opt/peeso/share/lod_bootstrap/
COPY data/membrane/ /opt/peeso/share/data/membrane/
COPY data/wikidata/ /opt/peeso/share/data/wikidata/
COPY data/dictionary/ /opt/peeso/share/data/dictionary/
COPY data/fairness/ /opt/peeso/share/data/fairness/
COPY data/content/ /opt/peeso/share/data/content/
COPY data/converse/ /opt/peeso/share/data/converse/
COPY data/terms/ /opt/peeso/share/data/terms/
COPY docker/peeso-entrypoint.sh docker/peeso-base.sh docker/peeso-health.sh /usr/local/bin/
RUN chmod 0755 /usr/local/bin/peeso-entrypoint.sh /usr/local/bin/peeso-base.sh /usr/local/bin/peeso-health.sh

ENV PEESO_VERSION=${VERSION} \
    PEESO_BASE_FORMAT=1 \
    PEESO_SHARE=/opt/peeso/share \
    PEESO_USER=default

LABEL org.opencontainers.image.title="peesoML" \
      org.opencontainers.image.description="Private, CPU-first personal AI: rule-based answers from credited knowledge images. No LLMs." \
      org.opencontainers.image.source="https://github.com/jimnpe/peesoML" \
      org.opencontainers.image.url="https://github.com/jimnpe/peesoML" \
      org.opencontainers.image.version="${VERSION}" \
      org.opencontainers.image.revision="${REVISION}" \
      org.opencontainers.image.licenses="AGPL-3.0"

USER peeso
WORKDIR /data
VOLUME ["/data/base", "/data/users", "/data/config", "/data/logs"]

# A real question, answered from the base built on first run.
HEALTHCHECK --interval=60s --timeout=30s --start-period=60s --retries=3 \
  CMD ["/usr/local/bin/peeso-health.sh"]

ENTRYPOINT ["/usr/bin/tini", "--", "/usr/local/bin/peeso-entrypoint.sh"]
CMD ["serve"]
