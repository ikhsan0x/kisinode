#!/bin/sh
# Installs or updates a Kisinode validator on a Linux server with systemd.
#
#   curl -fsSL https://kisinode.kevincode.space/install.sh | sudo sh
#
# Everything is in functions and the last line starts it, so that a download
# which was cut off does nothing.

# Filled in for every release, see .github/workflows/release.yml
VERSION=0.1.0
SHA256_X86_64=b8dc4193951951a0fed1da215da9ac7eabd850d36a7ba5870dbfb8391dc9c526
SHA256_AARCH64=d7556e22f4f22e7f073943487a5f20364bc3a01501ae93241ce966ceea643bc2
REPO=ikhsan0x/kisinode

INSTALLER=https://kisinode.kevincode.space/install.sh
SERVICE=kisinode
NODE_USER=kisinode
BIN=/usr/local/bin/kisinode
UNIT=/etc/systemd/system/kisinode.service
# Made by `kisinode dashboard connect`
TUNNEL=kisinode-tunnel
TUNNEL_UNIT=/etc/systemd/system/kisinode-tunnel.service
CLOUDFLARED=/usr/local/lib/kisinode/cloudflared
# Written by the node
STATE=/var/lib/kisinode
DATA=$STATE/data
WALLET=$STATE/validator.kisi
PASSWORD=$STATE/password
# Notes of this script. Owned by root, so that the node cannot change them
NOTES=/etc/kisinode
STATUS=http://127.0.0.1:5474/status
TMP=

say() { printf '%s\n' "$*"; }
warn() { printf 'Warning: %s\n' "$*" >&2; }
die() {
	printf 'Error: %s\n' "$*" >&2
	exit 1
}

usage() {
	cat <<EOF
Installs or updates a Kisinode validator. Running it again updates the program
and never touches the wallet or the data.

  curl -fsSL $INSTALLER | sudo sh
  curl -fsSL $INSTALLER | sudo sh -s -- COMMAND

Commands and options:
  --new-wallet   do not ask anything: make a new wallet without showing its words
  code           make a new login code for the dashboard
  uninstall      remove the service and the program, keep the wallet and the data
  --help         show this text
EOF
}

# Standard input is this script, so questions go to the terminal itself
has_tty() { (exec 3<>/dev/tty) 2>/dev/null; }

tell() { printf '%s\n' "$*" >/dev/tty; }

# ask TEXT: the answer is in $ANSWER
ask() {
	printf '%s ' "$1" >/dev/tty
	IFS= read -r ANSWER </dev/tty || die "no answer. Run the installer again to continue."
}

# The node's user runs everything that writes into its folder. Root never does,
# so a link planted there cannot lead root anywhere else.
#
# What needs no typing runs in a session of its own, with pipes only, so that
# nothing of that user can reach the terminal of root
as_node() {
	status=0
	output=$(setsid -w runuser -u "$NODE_USER" -- env KISINODE_PASSWORD_FILE="$PASSWORD" "$@" </dev/null 2>&1) ||
		status=$?
	[ -z "$output" ] || printf '%s\n' "$output"
	return "$status"
}

# Only to make or restore a wallet, which asks or shows something in the terminal
as_node_in_terminal() {
	runuser -u "$NODE_USER" -- env KISINODE_PASSWORD_FILE="$PASSWORD" "$@"
}

need_root() {
	[ "$(id -u)" = 0 ] || die "please run this as root, for example with sudo."
}

check_system() {
	[ "$(uname -s)" = Linux ] || die "this installer only works on Linux."
	case $(uname -m) in
	x86_64 | amd64) ARCH=x86_64 WANT=$SHA256_X86_64 ;;
	aarch64 | arm64) ARCH=aarch64 WANT=$SHA256_AARCH64 ;;
	*) die "this processor ($(uname -m)) is not supported, only x86_64 and arm64." ;;
	esac
	libc=$(getconf GNU_LIBC_VERSION 2>/dev/null) ||
		die "this system does not use glibc (Alpine and other musl systems are not supported). Use Ubuntu 22.04, Debian 12 or newer."
	libc=${libc##* }
	major=${libc%%.*}
	minor=${libc#*.}
	minor=${minor%%.*}
	[ "$major" -gt 2 ] || { [ "$major" -eq 2 ] && [ "$minor" -ge 35 ]; } ||
		die "this system is too old (glibc $libc, needed is 2.35). Use Ubuntu 22.04, Debian 12 or newer."
	[ -d /run/systemd/system ] || die "systemd is not running here, and the node runs as a systemd service."
	for command in curl sha256sum systemctl runuser useradd base64 timeout setsid; do
		command -v "$command" >/dev/null 2>&1 || die "the command '$command' is missing. Please install it first."
	done
	case $WANT in
	fill-in-at-release) die "the first release of Kisinode is not out yet. Nothing was installed. Please try again later." ;;
	*[!0-9a-f]* | '') die "this copy of the installer has no release filled in. Get it from $INSTALLER" ;;
	esac
}

check_resources() {
	# A server sold with 512 MB shows a bit less
	memory=$(sed -n 's/^MemTotal: *\([0-9]*\).*/\1/p' /proc/meminfo)
	[ "${memory:-0}" -ge 460000 ] || warn "this server has less than 512 MB of memory."
	disk=$(df -Pk /var/lib | sed -n '2s/^[^ ]* *[0-9]* *[0-9]* *\([0-9]*\) .*/\1/p')
	[ "${disk:-0}" -ge 5242880 ] || warn "less than 5 GB of disk space is free."
	if command -v timedatectl >/dev/null 2>&1 &&
		[ "$(timedatectl show -p NTPSynchronized --value 2>/dev/null)" = no ]; then
		warn "the clock is not synchronised, and a validator needs the right time. Try: sudo timedatectl set-ntp true"
	fi
}

hash_of() { sha256sum "$1" 2>/dev/null | cut -d' ' -f1; }

# Leaves the verified program in $TMP/kisinode
download() {
	# Not /tmp, which is often in memory: the speed test below writes to disk
	TMP=$(mktemp -d /var/tmp/kisinode.XXXXXX) || die "cannot make a temporary folder."
	base=${KISINODE_DOWNLOAD:-https://github.com/$REPO/releases/download/v$VERSION}
	say "Downloading kisinode $VERSION..."
	curl -fsSL --retry 3 -o "$TMP/kisinode" "$base/kisinode-linux-$ARCH" ||
		die "the download failed: $base/kisinode-linux-$ARCH"
	[ "$(hash_of "$TMP/kisinode")" = "$WANT" ] ||
		die "the downloaded file is not the expected one (wrong SHA-256). Nothing was installed."
	chmod 755 "$TMP/kisinode"
	"$TMP/kisinode" --version >/dev/null || die "the downloaded program does not run on this server. Nothing was installed."
}

# Brings the tunnel of the dashboard to what this version of the program expects.
# The validator does not depend on it, so a failure only warns
repair_tunnel() {
	[ -f "$NOTES/cloudflare.json" ] || return 0
	"$BIN" dashboard repair ||
		warn "the tunnel of the dashboard could not be updated. Try: sudo kisinode dashboard repair"
}

# Only tells. A slow server can still follow the chain
speed_test() {
	say "Testing how fast this server is (up to 20 seconds)..."
	if result=$(timeout 20 "$TMP/kisinode" speed --time 1 --only change_slot,clear_slot,blake2,hash_short --dir "$TMP" 2>/dev/null); then
		verdict=$(printf '%s\n' "$result" | tail -n 1)
		case $verdict in
		*'too slow'*) warn "$verdict" ;;
		*) say "$verdict" ;;
		esac
	else
		warn "the speed test did not finish. This server may be too slow for a validator."
	fi
}

setup_user() {
	if ! id "$NODE_USER" >/dev/null 2>&1; then
		useradd --system --user-group --home-dir "$STATE" --no-create-home \
			--shell /usr/sbin/nologin "$NODE_USER" || die "cannot make the user $NODE_USER."
	fi
	mkdir -p "$NOTES" "$STATE"
	chown "$NODE_USER:$NODE_USER" "$STATE"
	chmod 700 "$STATE"
	# A backup that somebody has copied here as root. Later on, only the node writes here
	if [ ! -f "$NOTES/installed" ]; then
		for file in "$WALLET" "$PASSWORD"; do
			[ ! -f "$file" ] || chown -h "$NODE_USER:$NODE_USER" "$file"
		done
	fi
	as_node mkdir -p "$DATA"
}

setup_password() {
	[ -f "$PASSWORD" ] && return
	[ ! -f "$WALLET" ] || die "$WALLET exists but $PASSWORD is missing. Put your copy of the password file back. A new one cannot open the wallet."
	# shellcheck disable=SC2016
	as_node sh -c 'umask 077 && head -c 32 /dev/urandom | base64 >"$1.new" && chmod 400 "$1.new" && mv "$1.new" "$1"' sh "$PASSWORD" ||
		die "cannot write $PASSWORD"
}

make_hidden_wallet() {
	as_node "$BIN" wallet create "$WALLET.new" >/dev/null || die "cannot make the wallet."
	as_node mv "$WALLET.new" "$WALLET"
	say "Made a new wallet. Its 24 words were not shown."
	say "The only backup is the two files $WALLET and $PASSWORD: copy both to a safe place."
}

make_new_wallet() {
	tell ""
	# The words go from the program straight to the terminal, never into a log
	as_node_in_terminal "$BIN" wallet create "$WALLET.new" >/dev/tty || die "cannot make the wallet."
	# Noted first: if the script stops now, the next run knows about it
	: >"$NOTES/words-unconfirmed"
	as_node mv "$WALLET.new" "$WALLET"
	tell ""
	ask "Type yes when you have written down the 24 words:"
	while [ "$ANSWER" != yes ]; do
		ask "Please write them down, then type yes:"
	done
	rm -f "$NOTES/words-unconfirmed"
}

restore_wallet() {
	tell ""
	tell "Important: a restored wallet must not run on any other machine or browser."
	tell "Two machines voting with one wallet costs 5% of the stake."
	ask "Type yes if it runs nowhere else:"
	[ "$ANSWER" = yes ] || die "stopped. No wallet was made."
	tell "Type or paste the 24 words on one line, with spaces. They stay invisible."
	for try in 1 2 3; do
		if as_node_in_terminal "$BIN" wallet restore "$WALLET.new" >/dev/tty; then
			as_node mv "$WALLET.new" "$WALLET"
			return
		fi
		[ "$try" = 3 ] || tell "Please try again."
	done
	die "the wallet was not restored. Run the installer again."
}

setup_wallet() {
	if [ -f "$WALLET" ]; then
		[ -f "$NOTES/words-unconfirmed" ] || return 0
		has_tty || die "run this in a terminal: the wallet of an earlier run is not confirmed yet."
		tell ""
		tell "An earlier run made a wallet, but you did not confirm its 24 words."
		tell "They cannot be shown again. If you do not have them, the only backup is the"
		tell "two files $WALLET and $PASSWORD."
		tell "(If this wallet was never used and you want another one, stop now with Ctrl+C,"
		tell "remove $WALLET and run the installer again.)"
		ask "Type yes to keep this wallet:"
		[ "$ANSWER" = yes ] || die "stopped."
		rm -f "$NOTES/words-unconfirmed"
		return 0
	fi
	# Left over from a run that stopped before the wallet was used
	as_node rm -f "$WALLET.new"
	rm -f "$NOTES/words-unconfirmed"
	if [ "$NEW_WALLET" = 1 ]; then
		make_hidden_wallet
		return
	fi
	tell ""
	tell "Your validator needs a wallet:"
	tell "  1) make a new one"
	tell "  2) restore one from its 24 words"
	ask "Type 1 or 2:"
	while [ "$ANSWER" != 1 ] && [ "$ANSWER" != 2 ]; do
		ask "Type 1 or 2:"
	done
	if [ "$ANSWER" = 1 ]; then make_new_wallet; else restore_wallet; fi
}

unit_text() {
	cat <<EOF
# Written by $INSTALLER. It is replaced on every update, so put changes
# into a drop-in: sudo systemctl edit $SERVICE
[Unit]
Description=Kisinode validator
Documentation=https://kisinode.kevincode.space
Wants=network-online.target
After=network-online.target
# Keeps trying forever
StartLimitIntervalSec=0

[Service]
User=$NODE_USER
Group=$NODE_USER
Environment=KISINODE_PASSWORD_FILE=$PASSWORD
ExecStart=$BIN join $DATA --wallet $WALLET --dashboard
Restart=always
RestartSec=5
# The node stops cleanly on SIGTERM
KillSignal=SIGTERM
TimeoutStopSec=30

StateDirectory=kisinode
StateDirectoryMode=0700
UMask=0077
# A crash must not write keys to the disk, neither as a dump nor into swap
LimitCORE=0
MemorySwapMax=0

NoNewPrivileges=yes
CapabilityBoundingSet=
AmbientCapabilities=
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
PrivateDevices=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectKernelLogs=yes
ProtectControlGroups=yes
ProtectClock=yes
ProtectHostname=yes
RestrictNamespaces=yes
RestrictRealtime=yes
RestrictSUIDSGID=yes
# Netlink is how the C library looks up which addresses this server has
RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6 AF_NETLINK
LockPersonality=yes
MemoryDenyWriteExecute=yes
SystemCallArchitectures=native
SystemCallFilter=@system-service

[Install]
WantedBy=multi-user.target
EOF
}

# Succeeds if the file has changed
write_unit() {
	[ -f "$UNIT" ] && [ "$(unit_text)" = "$(cat "$UNIT")" ] && return 1
	# shellcheck disable=SC2015
	unit_text >"$UNIT.new" && chmod 644 "$UNIT.new" && mv -f "$UNIT.new" "$UNIT" || die "cannot write $UNIT"
	systemctl daemon-reload
}

# copy_program FROM TO: the target is either the old file or the whole new one
copy_program() {
	# shellcheck disable=SC2015
	cp "$1" "$2.new" && chmod 755 "$2.new" && mv -f "$2.new" "$2" || die "cannot write $2"
}

height() {
	curl -fs --noproxy '*' --max-time 3 "$STATUS" 2>/dev/null |
		sed -n 's/.*"height": *\([0-9][0-9]*\).*/\1/p'
}

restarts() { systemctl show -p NRestarts --value "$SERVICE" 2>/dev/null || echo 0; }

# wait_healthy HEIGHT: the node answers, at least at this height, and stays up
wait_healthy() {
	first=$(restarts)
	for _ in $(seq 60); do
		now=$(height)
		if [ -n "$now" ] && [ "$now" -ge "$1" ]; then
			before=$(restarts)
			sleep 5
			if [ -n "$(height)" ] && [ "$(restarts)" = "$before" ]; then
				HEIGHT=$now
				return 0
			fi
		fi
		# It crashes again and again, so waiting does not help
		[ $(($(restarts) - first)) -lt 3 ] || return 1
		sleep 2
	done
	return 1
}

restart_node() {
	systemctl enable --quiet "$SERVICE" || die "cannot enable the service."
	systemctl restart "$SERVICE" || true
}

# Puts the program of before an update back
roll_back() {
	warn "the new version did not work. Putting the old one back..."
	copy_program "$BIN.previous" "$BIN"
	old=$(cat "$NOTES/update-unconfirmed")
	rm -f "$NOTES/update-unconfirmed"
	restart_node
	wait_healthy "${old:-0}" || die "the old version does not answer either. See: sudo journalctl -u $SERVICE -e"
	die "the update failed. The old version runs again at block $HEIGHT. See: sudo journalctl -u $SERVICE -e"
}

start_node() {
	say "Starting the node..."
	restart_node
	old=0
	[ ! -f "$NOTES/update-unconfirmed" ] || old=$(cat "$NOTES/update-unconfirmed")
	if ! wait_healthy "${old:-0}"; then
		[ ! -f "$NOTES/update-unconfirmed" ] || roll_back
		die "the node did not start. See: sudo journalctl -u $SERVICE -e  Then run the installer again."
	fi
	rm -f "$NOTES/update-unconfirmed"
}

show_code() {
	code_text=$(as_node "$BIN" dashboard code "$DATA") || die "cannot make a login code: $code_text"
	tell ""
	tell "$code_text"
}

welcome() {
	address=$(as_node "$BIN" wallet show "$WALLET" 2>/dev/null | sed -n 's/^Address: //p')
	say ""
	say "Your validator is running."
	say "Address of its wallet: $address"
	if has_tty; then
		show_code
	else
		say "For a login code: curl -fsSL $INSTALLER | sudo sh -s -- code"
	fi
	cat <<EOF

Open the dashboard from your own computer:
  ssh -L 5476:127.0.0.1:5476 user@SERVER
and then visit http://localhost:5476 in the browser.

Or with a domain of your own at Cloudflare:  sudo kisinode dashboard connect validator.example.com

Back up these two files and keep them secret:
  $WALLET
  $PASSWORD
EOF
}

install_node() {
	check_system
	# Before anything is downloaded or made
	if [ ! -f "$WALLET" ] && [ "$NEW_WALLET" = 0 ] && ! has_tty; then
		die "there is no terminal to ask you about the wallet. Run this in a terminal (ssh -t), or add: sh -s -- --new-wallet"
	fi
	check_resources

	program_changed=0
	if [ "$(hash_of "$BIN")" != "$WANT" ]; then
		program_changed=1
		download
		speed_test
	fi
	setup_user
	setup_password

	installed=0
	[ ! -f "$NOTES/installed" ] || installed=1
	if [ "$program_changed" = 1 ]; then
		# After an update that was never confirmed, the previous program is still
		# the last one that worked
		if [ "$installed" = 1 ] && [ -f "$BIN" ] && [ ! -f "$NOTES/update-unconfirmed" ]; then
			old=$(height)
			copy_program "$BIN" "$BIN.previous"
			echo "${old:-0}" >"$NOTES/update-unconfirmed"
		fi
		mkdir -p "${BIN%/*}"
		copy_program "$TMP/kisinode" "$BIN"
	fi
	setup_wallet
	unit_changed=0
	if write_unit; then unit_changed=1; fi

	if [ "$installed" = 1 ] && ! systemctl is-enabled --quiet "$SERVICE"; then
		# Somebody switched it off on purpose, maybe because the wallet moved
		rm -f "$NOTES/update-unconfirmed"
		say "Installed version $VERSION. The service is switched off and stays off."
		say "To start it: sudo systemctl enable --now $SERVICE"
	elif [ "$installed" = 0 ]; then
		start_node
		: >"$NOTES/installed"
		welcome
	elif [ "$program_changed$unit_changed" != 00 ] || [ -f "$NOTES/update-unconfirmed" ]; then
		start_node
		say "Updated to version $VERSION. The node answers at block $HEIGHT."
	else
		say "Version $VERSION is installed already. Nothing was changed."
		systemctl is-active --quiet "$SERVICE" ||
			say "The service is not running. To start it: sudo systemctl start $SERVICE"
	fi
	repair_tunnel
}

new_code() {
	[ -x "$BIN" ] && [ -f "$WALLET" ] || die "the node is not installed yet."
	has_tty || die "run this in a terminal, so that the code is not written into a log."
	show_code
}

uninstall() {
	say "A validator with stake should leave first: press Stop in the dashboard and wait"
	say "until it shows 'stopped'. If you have not, install again to do that."
	if [ -f "$NOTES/cloudflare.json" ]; then
		say "The dashboard is connected to a domain. To remove what that made at Cloudflare,"
		say "install again and run: sudo kisinode dashboard disconnect"
	fi
	# The note and the token of the tunnel stay, so that installing again connects it
	if [ -f "$TUNNEL_UNIT" ]; then
		systemctl disable --now --quiet "$TUNNEL" || systemctl stop "$TUNNEL" ||
			die "cannot stop the tunnel of the dashboard."
		rm -f "$TUNNEL_UNIT"
		systemctl daemon-reload
	fi
	rm -f "$CLOUDFLARED"
	rmdir "${CLOUDFLARED%/*}" 2>/dev/null || true
	if [ -f "$UNIT" ]; then
		systemctl disable --now --quiet "$SERVICE" || systemctl stop "$SERVICE" ||
			die "cannot stop the service."
		rm -f "$UNIT"
		systemctl daemon-reload
	fi
	rm -f "$BIN" "$BIN.new" "$BIN.previous" "$BIN.previous.new"
	rm -f "$NOTES/installed" "$NOTES/update-unconfirmed"
	say "Removed the service and the program."
	say "Kept $STATE with your wallet, its password and the record of its votes."
	say "Do not use this wallet on another machine without them."
}

cleanup() {
	[ -z "$TMP" ] || rm -rf "$TMP"
}

main() {
	set -eu
	NEW_WALLET=0
	command=install
	for argument in "$@"; do
		case $argument in
		--new-wallet) NEW_WALLET=1 ;;
		code | uninstall) command=$argument ;;
		-h | --help)
			usage
			return
			;;
		*) die "unknown option: $argument (try --help)" ;;
		esac
	done
	need_root
	# Nothing may read the rest of this script, and no password may come from outside
	exec </dev/null
	unset KISINODE_PASSWORD
	cd /
	umask 022
	trap cleanup EXIT
	trap 'exit 130' INT TERM HUP
	case $command in
	install) install_node ;;
	code) new_code ;;
	uninstall) uninstall ;;
	esac
}

main "$@"
