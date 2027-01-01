# Build stage: Blood toolchain + Clang
FROM debian:bookworm-slim AS build
RUN apt-get update && apt-get install -y --no-install-recommends curl sh zlib1g clang lld && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY . .
RUN curl -fsSL https://blood-lang.org/install.sh | sh \
  && $HOME/.blood/bin/blood check \
  && $HOME/.blood/bin/blood test \
  && $HOME/.blood/bin/blood build -o /out/artery

# Runtime: tiny image, DNS ports only
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* && apt-get clean
COPY --from=build /out/artery /usr/local/bin/artery
# non-root cannot bind :53 without the capability — grant it to the binary
RUN setcap cap_net_bind_service=+ep /usr/local/bin/artery || true
EXPOSE 53/udp 53/tcp
ENTRYPOINT ["/usr/local/bin/artery"]
CMD ["server", "--config", "/etc/artery/server.json"]
