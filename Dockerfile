# Build:  docker build -t buzz-meet-bot .
# Run:    docker run -d --restart unless-stopped --env-file .env --name meet-bot buzz-meet-bot
FROM rust:1-slim AS build
WORKDIR /src
RUN apt-get update && apt-get install -y --no-install-recommends git ca-certificates && rm -rf /var/lib/apt/lists/*
COPY . .
RUN cargo build --release --locked --bin meet-bot

FROM debian:stable-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* \
    && useradd --system --no-create-home meetbot
COPY --from=build /src/target/release/meet-bot /usr/local/bin/meet-bot
USER meetbot
ENTRYPOINT ["meet-bot"]
CMD ["run"]
