#!/bin/sh
# Runs a node of the test network that keeps every block and produces none. Takes
# the same options as `kisinode join`. With `--rpc 0.0.0.0:8545`, it also answers
# JSON-RPC, and `--behind-proxy` names the header with the address of the visitor.
set -eu

# A node without old data just asks the others again, so no volume is needed
exec kisinode join /data/v2/net --p2p 0.0.0.0:5475 "$@"
