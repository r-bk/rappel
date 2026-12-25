FROM ubuntu:26.04
RUN apt-get update \
    && apt-get install --yes --no-install-recommends \
        gpgv novnc ovmf qemu-system-x86 qemu-utils ubuntu-keyring websockify \
    && rm -rf /var/lib/apt/lists/* \
    && ln -s /vm/key.pub /usr/share/novnc/key.pub
COPY setup.sh /usr/share/novnc/setup.sh
