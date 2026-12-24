#!/bin/sh
# Runs a validator of the public test network. Its key is made here on the first
# start and never leaves this machine.
#
#   start-validator key   Only shows the public key, which has to be part of the
#                         network before the validator can start
#
# PEERS holds the addresses of the other validators, separated by spaces. Of two
# validators, only one has to name the other. PROXY_HEADER is the header in which
# the host writes the address of the visitor.
set -eu
umask 077

# Without the volume, every restart would silently make another key
if ! mountpoint -q /data; then
	echo "/data is not a volume" >&2
	exit 1
fi
# A new folder for every new network, so that nothing old is ever overwritten
mkdir -p /data/v2
cd /data/v2

if [ ! -f password ]; then
	head -c 32 /dev/urandom | base64 >password.new
	mv password.new password
fi
KISINODE_PASSWORD=$(cat password)
export KISINODE_PASSWORD

# The words would end up in the log. `validator.kisi` and `password` are the backup
# of this wallet, so keep copies of both
[ -f validator.kisi ] || kisinode wallet create validator.kisi >/dev/null

if [ "${1:-}" = key ]; then
	# In short, numbered lines, because hosts drop long ones and mix up the order
	kisinode wallet key validator.kisi | fold -w 100 | nl -b a -w 3 -s '|'
	exec sleep infinity
fi

for peer in $PEERS; do
	set -- "$@" --peer "$peer"
done
# TLS ends at the proxy in front, which also names the address of the visitor
exec kisinode join net --wallet validator.kisi --p2p 0.0.0.0:5475 \
	--behind-proxy="${PROXY_HEADER:-X-Real-IP}" "$@"
