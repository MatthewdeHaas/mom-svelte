# Wraps the static-musl `api` binary that CI built and tested. Nothing is
# compiled here. Build context is a directory holding just `api`.
# Base is pinned by digest. Its /etc/ssl/certs supplies the CA bundle.
FROM gcr.io/distroless/static-debian12:latest@sha256:d75cdd72874d4790092fcb1b058493ecf6bb5bf2b2b897045b00ff01d91843f2
COPY api /bin/api
ENV PORT=8080 RUST_LOG=info,sqlx::query=warn
EXPOSE 8080
USER 1000:1000
ENTRYPOINT ["/bin/api"]
