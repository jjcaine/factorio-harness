# Runtime image for the bridge + the nanocode agent it spawns.
# nc is a glibc binary, so this is Debian rather than Alpine/distroless.
# Binaries are bind-mounted at run time (see infra/run-bridge.sh), so the image
# only needs certificates, git, the Go toolchain (so the builder can build and
# check its changes) and an unprivileged user for the agent.
FROM debian:bookworm-slim
ARG GO_VERSION=1.27.5
ARG GO_SHA256=174b28eaedab04ef98bf14ee72d24122d14f66fcde618c76028b61d9f88fff91
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates git curl \
 && curl -fsSL -o /tmp/go.tgz https://go.dev/dl/go${GO_VERSION}.linux-amd64.tar.gz \
 && echo "${GO_SHA256}  /tmp/go.tgz" | sha256sum -c - \
 && tar -C /usr/local -xzf /tmp/go.tgz && rm /tmp/go.tgz \
 && apt-get purge -y curl && apt-get autoremove -y && rm -rf /var/lib/apt/lists/* \
 && useradd -u 1000 -m agent
ENV PATH=/usr/local/go/bin:$PATH
ENTRYPOINT ["/opt/harness/bridge"]
