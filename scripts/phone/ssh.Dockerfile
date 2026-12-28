# Disposable SSH and HTTPS endpoints for scripts/test-native-phone-ssh.
FROM node:22-bookworm-slim
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    openssh-client openssh-server nginx openssl python3 socat \
    && rm -f /etc/ssh/ssh_host_* && rm -rf /var/lib/apt/lists/* \
    && usermod -p '*' node
