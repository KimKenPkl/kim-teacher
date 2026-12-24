FROM rust:1-slim AS build
WORKDIR /app
RUN rustup target add wasm32-unknown-unknown \
 && apt-get update && apt-get install -y --no-install-recommends curl ca-certificates \
 && curl -fsSL https://github.com/trunk-rs/trunk/releases/download/v0.22.3/trunk-x86_64-unknown-linux-gnu.tar.gz | tar -xzf - -C /usr/local/bin \
 && rm -rf /var/lib/apt/lists/*
COPY . .
RUN cd frontend && trunk build --release --public-url /assets/
RUN cargo build --release
FROM debian:bookworm-slim
WORKDIR /app
COPY --from=build /app/target/release/kim-teacher /usr/local/bin/kim-teacher
COPY --from=build /app/frontend/dist /app/frontend/dist
ENV PORT=3000 HOST=0.0.0.0 AUTH_REQUIRED=1 DATABASE_URL=/data/kim-teacher.db
RUN mkdir -p /data
EXPOSE 3000
CMD ["kim-teacher"]
