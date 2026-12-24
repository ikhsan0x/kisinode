# A validator with everything it needs. Expects a volume at /data.
# Build from the root of the repository: docker build -f deploy/Dockerfile .
FROM rust:1.100.1-slim-trixie AS build
WORKDIR /src
COPY . .
# The image already has this version, so do not download the extra targets
ENV RUSTUP_TOOLCHAIN=1.100.1
RUN cargo build --locked --release -p kisinode

FROM debian:trixie-slim
COPY --from=build /src/target/release/kisinode /usr/local/bin/
COPY deploy/start.sh /usr/local/bin/start-validator
EXPOSE 5475
CMD ["start-validator"]
