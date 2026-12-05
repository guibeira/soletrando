FROM rust:1.100-bookworm

RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        libfontconfig1-dev libxkbcommon-dev libxkbcommon-x11-dev pkg-config \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src/ ./src/
COPY assets/ ./assets/
RUN cargo build --locked
