#!/bin/sh
# Runs the validator of a test network. The first start creates the network.
set -eu
umask 077

# Without the volume, every restart would silently begin another network
if ! mountpoint -q /data; then
	echo "/data is not a volume" >&2
	exit 1
fi
cd /data

if [ ! -f password ]; then
	head -c 32 /dev/urandom | base64 >password.new
	mv password.new password
fi
KISINODE_PASSWORD=$(cat password)
export KISINODE_PASSWORD

if [ ! -f net/genesis.json ]; then
	# The words would end up in the log. `validator.kisi` and `password` are the
	# backup of this wallet, so keep copies of both
	[ -f validator.kisi ] || kisinode wallet create validator.kisi >/dev/null
	# OWNER is the address that receives the initial coins
	kisinode init net --wallet validator.kisi --owner "$OWNER"
fi

# Public. The website needs it, and so does everybody who runs another node
cat net/genesis.json

# TLS ends at the proxy in front, which also names the address of the visitor
exec kisinode run net --wallet validator.kisi --p2p 0.0.0.0:5475 --behind-proxy
