# Run a validator on a server

A small rented Linux server can run a validator day and night. One command installs the node as a service, with a dashboard that only you can open.

The [step by step tutorial](https://kisinode.kevincode.space/run-validator) covers renting the server, installing, opening the dashboard, registering, updating, backing up and moving.

## Before you start

- A server with Ubuntu 22.04 or newer, or Debian 12 or newer, 1 processor core, 1 GB of memory and 10 GB of disk.
- At least 1,010 KISI: 1,000 for the stake and 10 for the registration, plus a little for fees.
- A new wallet only for the validator. Whoever has root on the server can take it.

**Never run the same wallet on two machines.** The two would vote against each other, 5% of the stake is lost, and the validator is banned.
