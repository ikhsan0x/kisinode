# The node, with a script for the validator and one for everybody else. Both keep
# their data in /data.
# Build from the root of the repository: docker build -f deploy/Dockerfile .
FROM rust:1.100.1-slim-trixie AS build
WORKDIR /src
COPY . .
# The image already has this version, so do not download the extra targets
ENV RUSTUP_TOOLCHAIN=1.100.1
RUN cargo build --locked --release -p kisinode
RUN apt-get update && apt-get install -y --no-install-recommends jq
RUN jq .genesis web/static/network.json > genesis.json

FROM debian:trixie-slim
COPY --from=build /src/target/release/kisinode /usr/local/bin/
COPY --from=build /src/genesis.json /usr/local/share/kisinode/
COPY deploy/start.sh /usr/local/bin/start-validator
COPY deploy/join.sh /usr/local/bin/join-network
EXPOSE 5475
CMD ["start-validator"]
