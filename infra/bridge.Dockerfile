# Runtime image for the bridge, the nanocode agent it starts, and the agent's hand.
# nc is a glibc binary, so this is Debian rather than Alpine/distroless.
# Binaries are bind-mounted at run time (see infra/run-bridge.sh). The image has:
#   git + Go   so the bridge can check and build approved changes, and the agent can
#              build and test in its hand (same image, separate container)
#   curl       the supervisor's health check
#   ssh        the supervisor pushes approved commits with a deploy key
FROM debian:bookworm-slim
ARG GO_VERSION=1.27.5
ARG GO_SHA256=174b28eaedab04ef98bf14ee72d24122d14f66fcde618c76028b61d9f88fff91
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates git curl openssh-client \
 && curl -fsSL -o /tmp/go.tgz https://go.dev/dl/go${GO_VERSION}.linux-amd64.tar.gz \
 && echo "${GO_SHA256}  /tmp/go.tgz" | sha256sum -c - \
 && tar -C /usr/local -xzf /tmp/go.tgz && rm /tmp/go.tgz \
 && ln -s /usr/local/go/bin/go /usr/local/go/bin/gofmt /usr/local/bin/ \
 && rm -rf /var/lib/apt/lists/* \
 && useradd -u 1000 -m agent
ENV PATH=/usr/local/go/bin:$PATH
COPY supervise.sh /opt/supervise.sh
ENTRYPOINT ["/bin/sh", "/opt/supervise.sh"]
