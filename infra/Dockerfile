# Multi-stage Dockerfile for local LobSim API + static web bundle
# Cost: $0 (local Docker only; public demo deploys to GitHub Pages).

FROM rust:1.83-slim AS rust-builder
WORKDIR /app
COPY Cargo.toml Cargo.lock* rust-toolchain.toml ./
COPY crates ./crates
RUN cargo build --release -p lobsim-api

FROM debian:bookworm-slim
RUN useradd --create-home --shell /bin/false lobsim
USER lobsim
WORKDIR /home/lobsim
COPY --from=rust-builder /app/target/release/lobsim-api /usr/local/bin/lobsim-api
ENV LOBSIM_BIND=0.0.0.0:8080
EXPOSE 8080
CMD ["lobsim-api"]
