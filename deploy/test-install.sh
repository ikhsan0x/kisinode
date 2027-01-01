#!/bin/sh
# Tests web/static/install.sh on a machine with a real systemd. It installs,
# breaks and removes a validator, so only run it on a machine that is thrown away:
#
#   sudo env KISINODE_TEST=1 sh deploy/test-install.sh target/release/kisinode
#
# Needs curl, python3, setsid and script (util-linux). The node tries to reach the
# public network, but nothing here depends on whether it does.
set -eu

[ "${KISINODE_TEST:-}" = 1 ] || { echo "Set KISINODE_TEST=1 on a machine that is thrown away." >&2; exit 2; }
[ "$(id -u)" = 0 ] || { echo "Run this as root." >&2; exit 2; }
PROGRAM=$(realpath "$1")
INSTALLER=$(dirname "$(realpath "$0")")/../web/static/install.sh

BIN=/usr/local/bin/kisinode
UNIT=/etc/systemd/system/kisinode.service
STATE=/var/lib/kisinode
NOTES=/etc/kisinode
PORT=8765
# Never wipes a real validator by accident
for path in "$STATE" "$UNIT" "$BIN" "$NOTES"; do
	[ ! -e "$path" ] || { echo "$path exists already. This is not an empty machine." >&2; exit 2; }
done

case $(uname -m) in
aarch64 | arm64) ARCH=aarch64 ;;
*) ARCH=x86_64 ;;
esac

WORK=$(mktemp -d)
SERVER=
cleanup() {
	status=$?
	if [ "$status" != 0 ]; then
		echo "--- output of the last run ---"
		cat "$WORK/out" 2>/dev/null || true
		echo "--- journal ---"
		journalctl -u kisinode -n 50 --no-pager 2>/dev/null || true
	fi
	[ -z "$SERVER" ] || kill "$SERVER" 2>/dev/null || true
	rm -rf "$WORK"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

step() { printf '\n== %s\n' "$*"; }
fail() {
	echo "FAILED: $*" >&2
	exit 1
}
hash_of() { sha256sum "$1" | cut -d' ' -f1; }

# release NAME FILE: serves FILE as a release, with an installer that expects it
release() {
	mkdir -p "$WORK/www/$1"
	cp "$2" "$WORK/www/$1/kisinode-linux-$ARCH"
	hash=$(hash_of "$2")
	sed -e "s/^SHA256_X86_64=.*/SHA256_X86_64=$hash/" \
		-e "s/^SHA256_AARCH64=.*/SHA256_AARCH64=$hash/" "$INSTALLER" >"$WORK/$1.sh"
}

# install NAME [ARGUMENTS]: piped into sh like from curl, without a terminal
install() {
	name=$1
	shift
	# shellcheck disable=SC2002
	cat "$WORK/$name.sh" | KISINODE_DOWNLOAD="http://127.0.0.1:$PORT/$name" \
		setsid -w sh -s -- "$@" >"$WORK/out" 2>&1
}
said() { grep -q -- "$1" "$WORK/out" || fail "the installer did not say: $1"; }

answers() {
	for _ in $(seq 60); do
		curl -fs --noproxy '*' --max-time 2 http://127.0.0.1:5474/status | grep -q '"height"' && return 0
		sleep 1
	done
	return 1
}
main_pid() { systemctl show -p MainPID --value kisinode; }

nothing_installed() {
	# shellcheck disable=SC2015
	[ ! -e "$BIN" ] && [ ! -e "$UNIT" ] && [ ! -e "$STATE" ] && ! id kisinode >/dev/null 2>&1 ||
		fail "something was installed"
}

mkdir "$WORK/www"
python3 -m http.server "$PORT" --bind 127.0.0.1 --directory "$WORK/www" >/dev/null 2>&1 &
SERVER=$!
release good "$PROGRAM"
for _ in $(seq 20); do
	curl -fs --noproxy '*' -o /dev/null "http://127.0.0.1:$PORT/" && break
	sleep 0.5
done

step "A script that was cut off does nothing"
export KISINODE_DOWNLOAD="http://127.0.0.1:$PORT/good"
head -n -1 "$WORK/good.sh" | setsid -w sh -s -- --new-wallet >"$WORK/out" 2>&1 || fail "without the last line"
nothing_installed
for lines in 20 100 200 300; do
	head -n "$lines" "$WORK/good.sh" | setsid -w sh -s -- --new-wallet >"$WORK/out" 2>&1 || true
	nothing_installed
done
unset KISINODE_DOWNLOAD

step "A wrong hash is refused"
release wrong "$PROGRAM"
echo changed >>"$WORK/www/wrong/kisinode-linux-$ARCH"
! install wrong --new-wallet || fail "accepted a wrong file"
said "wrong SHA-256"
nothing_installed

step "Without a terminal nothing happens"
! install good || fail "installed without a terminal"
said "no terminal"
nothing_installed

step "An interrupted install continues with the same wallet"
# Kills the installer at the moment it would start the node
mkdir "$WORK/shim"
cat >"$WORK/shim/systemctl" <<EOF
#!/bin/sh
[ "\$1" != enable ] || { kill -9 \$PPID; exit 1; }
exec $(command -v systemctl) "\$@"
EOF
chmod 755 "$WORK/shim/systemctl"
! (PATH="$WORK/shim:$PATH" && install good --new-wallet) || fail "was not interrupted"
[ -f "$STATE/validator.kisi" ] || fail "no wallet yet"
[ ! -e "$NOTES/installed" ] || fail "counted as installed"
wallet=$(hash_of "$STATE/validator.kisi")
password=$(hash_of "$STATE/password")

step "Fresh install"
install good --new-wallet || fail "the install failed"
said "Your validator is running"
said "Address of its wallet: ."
answers || fail "no answer from /status"
[ "$(hash_of "$STATE/validator.kisi")" = "$wallet" ] || fail "made a second wallet"
[ "$(hash_of "$STATE/password")" = "$password" ] || fail "made a second password"
[ "$(stat -c '%U %a' "$STATE")" = "kisinode 700" ] || fail "rights of $STATE"
[ "$(stat -c '%U %a' "$STATE/password")" = "kisinode 400" ] || fail "rights of the password"
[ "$(stat -c '%U %a' "$STATE/validator.kisi")" = "kisinode 600" ] || fail "rights of the wallet"
[ "$(ps -o user= -p "$(main_pid)" | tr -d ' ')" = kisinode ] || fail "runs as another user"
! systemd-analyze verify "$UNIT" 2>&1 | grep "kisinode.service" || fail "systemd does not like the unit"
systemctl is-enabled --quiet kisinode || fail "not enabled"

step "The dashboard answers"
page=
for _ in $(seq 30); do
	page=$(curl -s --noproxy '*' -o /dev/null -w '%{http_code}' http://127.0.0.1:5476/) || true
	[ "$page" = 200 ] && break
	sleep 1
done
[ "$page" = 200 ] || fail "the page of the dashboard: $page"
code=$(runuser -u kisinode -- "$BIN" dashboard code "$STATE/data" | sed -n 's/^  *\([a-z0-9][a-z0-9 -]*\)$/\1/p')
[ -n "$code" ] || fail "no login code"
login=$(curl -s --noproxy '*' -o /dev/null -w '%{http_code}' \
	-H 'Origin: http://127.0.0.1:5476' -H 'Content-Type: application/json' \
	-d "{\"code\":\"$code\"}" http://127.0.0.1:5476/api/login)
[ "$login" = 204 ] || fail "the login with the code: $login"

step "A second run changes nothing"
pid=$(main_pid)
before=$(stat -c '%i %Y' "$BIN" "$UNIT" "$STATE/validator.kisi" "$STATE/password")
install good || fail "the second run failed"
said "Nothing was changed"
[ "$(main_pid)" = "$pid" ] || fail "restarted the node"
[ "$(stat -c '%i %Y' "$BIN" "$UNIT" "$STATE/validator.kisi" "$STATE/password")" = "$before" ] || fail "changed a file"

step "A changed unit file is put back"
echo '# changed' >>"$UNIT"
install good || fail "the run failed"
! grep -q '^# changed' "$UNIT" || fail "the unit was not put back"
[ "$(main_pid)" != "$pid" ] || fail "did not restart"

step "A killed node starts again"
pid=$(main_pid)
kill -9 "$pid"
for _ in $(seq 30); do
	now=$(main_pid)
	[ "$now" != 0 ] && [ "$now" != "$pid" ] && break
	sleep 1
done
[ "$now" != 0 ] && [ "$now" != "$pid" ] || fail "not restarted"
answers || fail "no answer after the restart"

step "Update"
cp "$PROGRAM" "$WORK/newer"
# Changes the hash and nothing else, for a program as well as for a script
printf '\n# newer\n' >>"$WORK/newer"
release newer "$WORK/newer"
install newer || fail "the update failed"
said "Updated to version"
answers || fail "no answer after the update"
[ "$(hash_of "$BIN")" = "$(hash_of "$WORK/newer")" ] || fail "not the new program"
[ "$(hash_of "$BIN.previous")" = "$(hash_of "$PROGRAM")" ] || fail "the old program is not kept"
[ "$(hash_of "$STATE/validator.kisi")" = "$wallet" ] || fail "the wallet changed"

step "A program that does not run is not installed"
printf '#!/bin/sh\nexit 1\n' >"$WORK/dead"
release dead "$WORK/dead"
pid=$(main_pid)
! install dead || fail "installed a program that does not run"
[ "$(hash_of "$BIN")" = "$(hash_of "$WORK/newer")" ] || fail "replaced the program"
[ "$(main_pid)" = "$pid" ] || fail "restarted the node"

step "A broken new version is rolled back"
# shellcheck disable=SC2016
printf '#!/bin/sh\n[ "$1" = --version ] && exit 0\nexit 1\n' >"$WORK/broken"
release broken "$WORK/broken"
! install broken || fail "the broken version counted as fine"
said "The old version runs again"
[ "$(hash_of "$BIN")" = "$(hash_of "$WORK/newer")" ] || fail "the old program is not back"
[ ! -e "$NOTES/update-unconfirmed" ] || fail "the update still counts as open"
systemctl is-active --quiet kisinode || fail "the service does not run"
answers || fail "no answer after the rollback"

step "Uninstall keeps the wallet"
install good uninstall || fail "uninstall failed"
[ ! -e "$BIN" ] && [ ! -e "$UNIT" ] && [ ! -e "$BIN.previous" ] || fail "something is left"
! systemctl is-active --quiet kisinode || fail "still running"
[ "$(hash_of "$STATE/validator.kisi")" = "$wallet" ] || fail "the wallet is gone"
install good || fail "install after uninstall failed"
[ "$(hash_of "$STATE/validator.kisi")" = "$wallet" ] || fail "made another wallet"
answers || fail "no answer"

wipe() {
	install good uninstall || fail "uninstall failed"
	userdel kisinode
	rm -rf "$STATE" "$NOTES"
}

step "The two files of a backup are enough"
cp "$STATE/validator.kisi" "$STATE/password" "$WORK/"
wipe
mkdir -p "$STATE"
# As somebody does who copies them back as root
cp "$WORK/validator.kisi" "$WORK/password" "$STATE/"
chown root:root "$STATE/validator.kisi" "$STATE/password"
chmod 600 "$STATE/validator.kisi" "$STATE/password"
install good || fail "install with a backup failed"
[ "$(hash_of "$STATE/validator.kisi")" = "$wallet" ] || fail "did not use the backup"
answers || fail "no answer with the backup"

# The installer in a pseudo terminal, which `script` of util-linux makes. What is
# written into file descriptor 3 is typed there, and $WORK/tty shows the screen
start_in_terminal() {
	rm -f "$WORK/keys" "$WORK/tty"
	mkfifo "$WORK/keys"
	: >"$WORK/tty"
	KISINODE_DOWNLOAD="http://127.0.0.1:$PORT/good" setsid -w script -qefc \
		"cat $WORK/good.sh | sh" /dev/null <"$WORK/keys" >"$WORK/tty" 2>&1 &
	TERMINAL=$!
	exec 3>"$WORK/keys"
}
wait_for() {
	for _ in $(seq 180); do
		grep -q -- "$1" "$WORK/tty" && return 0
		sleep 1
	done
	cp "$WORK/tty" "$WORK/out"
	fail "the terminal never showed: $1"
}
type_line() {
	sleep 1
	printf '%s\n' "$1" >&3
}
finish_terminal() {
	wait_for "Back up these two files"
	wait "$TERMINAL" || fail "the installer failed in the terminal"
	exec 3>&-
}
address() { tr -d '\r' <"$WORK/tty" | sed -n 's/^Address of its wallet: //p'; }
words_not_logged() {
	! journalctl --no-pager | grep -qF -- "$1" || fail "words in the journal"
	! grep -rqF -- "$1" "$NOTES" "$STATE/data" || fail "words in a file"
}

step "A new wallet in a terminal"
wipe
start_in_terminal
wait_for "Type 1 or 2"
type_line 1
wait_for "Type yes when you have written down"
type_line no
wait_for "Please write them down"
type_line yes
wait_for "Login code"
finish_terminal
words=$(tr -d '\r' <"$WORK/tty" | grep -E '^ *[0-9]+\. ' |
	grep -oE '[0-9]+\. +[a-z]+' | awk '{ print $2 }' | tr '\n' ' ' | sed 's/ $//')
[ "$(echo "$words" | wc -w)" = 24 ] || fail "not 24 words on the screen"
first=$(address)
[ -n "$first" ] || fail "no address"
answers || fail "no answer"
words_not_logged "$words"
words_not_logged "$(echo "$words" | cut -d' ' -f1-3)"

step "Restore from the 24 words in a terminal"
wipe
start_in_terminal
wait_for "Type 1 or 2"
type_line 2
wait_for "Type yes if it runs nowhere else"
type_line yes
wait_for "Type the 24 words:"
type_line "$words"
finish_terminal
[ "$(address)" = "$first" ] || fail "another address after the restore"
answers || fail "no answer"
words_not_logged "$words"
words_not_logged "$(echo "$words" | cut -d' ' -f1-3)"

step "A new login code"
# Notes whether what runs as the node's user has the terminal
mkdir "$WORK/shim-terminal"
cat >"$WORK/shim-terminal/runuser" <<EOF
#!/bin/sh
if (exec 3<>/dev/tty) 2>/dev/null || [ -t 0 ] || [ -t 1 ] || [ -t 2 ]; then
	echo "\$*" >>"$WORK/with-terminal"
fi
exec $(command -v runuser) "\$@"
EOF
chmod 755 "$WORK/shim-terminal/runuser"
# `script` hands its standard input to the terminal, so the installer is a file here
setsid -w script -qefc "PATH=$WORK/shim-terminal:$PATH sh $WORK/good.sh code" /dev/null </dev/null >"$WORK/out" 2>&1 || fail "no code"
said "Login code"
[ ! -e "$WORK/with-terminal" ] || fail "the node's user got the terminal: $(cat "$WORK/with-terminal")"
! install good code || fail "wrote a code without a terminal"

printf '\nAll tests of the installer passed.\n'
