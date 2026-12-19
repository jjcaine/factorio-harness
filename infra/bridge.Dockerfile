# Runtime image for the bridge + the nanocode agent it spawns.
# nc is a glibc binary, so this is Debian rather than Alpine/distroless.
# Binaries are bind-mounted at run time (see infra/run-bridge.sh), so the image
# only needs certificates and an unprivileged user for the agent.
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates git \
 && rm -rf /var/lib/apt/lists/* \
 && useradd -u 1000 -m agent
ENTRYPOINT ["/opt/harness/bridge"]
