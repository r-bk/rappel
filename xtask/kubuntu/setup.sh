#!/bin/sh
set -eu

if [ "$(id -un)" != rappel ]; then
    echo "setup.sh: the user of the VM must be named rappel" >&2
    exit 1
fi

mkdir -p ~/.ssh
chmod 700 ~/.ssh
wget -qO ~/.ssh/authorized_keys http://10.0.2.2:6080/key.pub
echo "rappel ALL=(ALL) NOPASSWD: ALL" | sudo tee /etc/sudoers.d/rappel >/dev/null

kwriteconfig6 --file kscreenlockerrc --group Daemon --key Autolock false
kwriteconfig6 --file powerdevilrc --group AC --group SuspendAndShutdown \
    --key AutoSuspendAction 0
kwriteconfig6 --file powerdevilrc --group AC --group Display \
    --key TurnOffDisplayWhenIdle false
kwriteconfig6 --file powerdevilrc --group AC --group Display \
    --key DimDisplayWhenIdle false

sudo apt-get update
sudo DEBIAN_FRONTEND=noninteractive apt-get --yes full-upgrade
sudo DEBIAN_FRONTEND=noninteractive apt-get --yes install openssh-server
echo "setup.sh: done"
