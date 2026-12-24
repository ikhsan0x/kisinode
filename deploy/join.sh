#!/bin/sh
# Runs a node of the test network that keeps every block and produces none. Takes
# the same options as `kisinode run`, for example:
#   join-network --peer wss://node.kevincode.space --behind-proxy
set -eu

# A node without old data just asks the others again, so no volume is needed
mkdir -p /data/net
cd /data
[ -f net/genesis.json ] || cp /usr/local/share/kisinode/genesis.json net/

exec kisinode run net --p2p 0.0.0.0:5475 "$@"
