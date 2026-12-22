#!/bin/sh
# usbnet.sh: Live view over the USB cable (docs/KINDLE.md, Live view over the USB cable) as Grimoire runs it.
#   up PORT [PID]  make the Kindle a network adapter for the computer on its USB port, for Grimoire's port
#               PORT. It says at once that the port is ready; a watcher it leaves running gives the computer
#               an address when one is plugged in, takes it back when it is unplugged, and undoes everything
#               when the Kindle's own USB service (volumd) wakes or Grimoire (PID, else the caller) is gone
#   down        undo it: safe at any time, twice, in the middle of "up" and with nothing up
#   stop-owned  the same, for the launcher's restore: before volumd goes on
#   status      what is up, and whether a computer is on the cable
# Each prints a report of name=value lines: state (off, up or refused), reason (with refused, and with off when the
# watcher ended it: busy, usbnet, unsupported, failed, gone), link and lease (0 or 1), address, interface, and watcher
# (with up: that process's id, so that Grimoire can tell by itself when it is gone).
#
# The USB port has one owner at a time. "up" refuses while any gadget is on the port, while volumd runs unpaused,
# beside another USB network (its interface is used as it is), and on a Kindle without the kernel's parts (configfs,
# RNDIS, ECM). It loads modules by name and removes only those it loaded; it makes a gadget of its own, "grimoire",
# and never touches the system's. Everything it keeps is in /tmp/grimoire-usbnet, in memory: no service, no boot
# setting, nothing on the system partition. The firewall is opened on the cable's interface only, for Grimoire's
# port and for the address a computer asks for (DHCP), and closed again; what the Kindle's own rules let through
# there besides (all of usb0, and everything where the default is to accept) this script neither opens nor closes. No
# address given to a computer names a router or a DNS server, so its own way to the internet stays as it was.
#
# GRIMOIRE_USB_MAC: the adapter's two hardware addresses, the computer's side then the Kindle's (Grimoire makes them
# at random once and keeps them): never logged. GRIMOIRE_ROOT: the data folder, for grimoire.log. GRIMOIRE_SYSROOT,
# GRIMOIRE_TMP and GRIMOIRE_USB_TICK: tests only.
set -u
PATH=$PATH:/usr/sbin:/usr/bin:/sbin:/bin
export PATH
umask 077
SYS=${GRIMOIRE_SYSROOT:-}
LOG=${GRIMOIRE_ROOT:-/mnt/us/grimoire}/grimoire.log
STATE=${GRIMOIRE_TMP:-/tmp}/grimoire-usbnet
# Beside it, links that name nothing (made in one step, never through a link someone else put there):
LOCK=$STATE.lock  # the run under way, naming its pid
STOP=$STATE.stop  # with a pid at its end: a "down" that waits, for which an "up" under way gives up
WHY=$STATE.why    # why the watcher ended it by itself, for "status"
GADGETS=$SYS/sys/kernel/config/usb_gadget
G=$GADGETS/grimoire
NET=$SYS/sys/class/net

say() { { echo "$(date '+%F %T') usbnet.sh: $*" >>"$LOG"; } 2>/dev/null; }

# A twentieth of a second, counted in STEP twentieths. The Kindle's busybox sleep takes whole seconds only.
nap() {
    STEP=1
    usleep 50000 2>/dev/null && return 0
    sleep 0.05 2>/dev/null && return 0
    sleep 1
    STEP=20
}
# late SINCE SECONDS: more than so many went by, whatever the naps took (on a busy Kindle they are longer).
clock() {  # sets CLOCK
    CLOCK=""
    { read -r CLOCK _ </proc/uptime; } 2>/dev/null
    CLOCK=${CLOCK%%.*}
    [ -n "$CLOCK" ] || CLOCK=$(date +%s)
}
late() { clock; [ $((CLOCK - $1)) -gt "$2" ]; }
first_line() { LINE=""; { read -r LINE <"$1"; } 2>/dev/null; }  # sets LINE
# The process runs. One that has ended and that nobody has waited for (state Z) does not.
runs() {
    kill -0 "$1" 2>/dev/null || return 1
    first_line "$SYS/proc/$1/stat"
    case "$LINE" in *") Z "*) return 1 ;; esac
}

# ---- one run at a time ----

named() {  # sets NAMED to the word a link of this script's holds
    NAMED=$(ls -ld "$1" 2>/dev/null)
    case "$NAMED" in *' -> is-'*) NAMED=${NAMED##*' -> is-'} ;; *) NAMED="" ;; esac
}
# What a process was started as (a Kindle always has /proc; the tests' computer may not).
command_of() {
    if [ -d /proc/self ]; then tr '\000' ' ' <"/proc/$1/cmdline" 2>/dev/null; else ps -o command= -p "$1" 2>/dev/null; fi
}
# take_lock TWENTIETHS [force]: waits that long for a run under way. One that was killed leaves its lock: it is
# taken over at once. With force, one still running after that is killed, and its lock taken.
take_lock() {
    clock
    since=$CLOCK
    waited=0
    broke=""
    until ln -s "is-$$" "$LOCK" 2>/dev/null; do
        named "$LOCK"
        if [ -n "$NAMED" ] && ! runs "$NAMED"; then
            dead=$NAMED
            named "$LOCK"
            [ "$NAMED" = "$dead" ] && rm -f "$LOCK"
            broke=yes
        elif [ "$waited" -ge "$1" ] || late "$since" $(($1 / 20)); then
            [ "${2:-}" = force ] || return 1
            case "$(command_of "$NAMED")" in
            *usbnet.sh*)
                say "a run is stuck: ending it"
                kill -KILL "$NAMED" 2>/dev/null
                ;;
            esac
            nap; nap; nap; nap  # (what it had started ends)
            rm -f "$LOCK"
            broke=yes
        fi
        nap
        waited=$((waited + STEP))
        [ "$waited" -lt 400 ] || return 1
    done
    trap give_lock EXIT
    [ -z "$broke" ] && return 0
    # (two runs may have found the same dead lock: the one whose link stands has it)
    nap; nap
    named "$LOCK"
    [ "$NAMED" = "$$" ]
}
give_lock() {
    named "$LOCK"
    [ "$NAMED" = "$$" ] && rm -f "$LOCK"
    trap - EXIT
}

# ---- what is on the port ----

# volumd, the Kindle's USB service, runs and is not paused (the launcher or KOReader stops it, state T, for as long
# as Grimoire is open). Reads /proc alone while it is where it was: the watcher asks every second.
VOLUMD=""
volumd_at() {  # sets V_STATE for the pid, fails when it is not volumd (any more)
    V_LINE=""
    { read -r V_LINE <"$SYS/proc/$1/stat"; } 2>/dev/null
    case "$V_LINE" in *"(volumd) "*) ;; *) return 1 ;; esac
    V_STATE=${V_LINE##*") "}
    V_STATE=${V_STATE%% *}
}
volumd_awake() {
    for v in $VOLUMD; do volumd_at "$v" || { VOLUMD=""; break; }; done
    [ -n "$VOLUMD" ] || VOLUMD=$(pidof volumd 2>/dev/null)
    for v in $VOLUMD; do
        volumd_at "$v" || return 0  # (it cannot be read: taken as awake)
        [ "$V_STATE" = T ] || return 0
    done
    return 1
}
port_taken() {  # another gadget is on a USB port
    for u in "$GADGETS"/*/UDC; do
        if [ ! -e "$u" ] || [ "$u" = "$G/UDC" ]; then continue; fi
        first_line "$u"
        [ -n "$LINE" ] && return 0
    done
    return 1
}
other_usbnet() {  # someone else's USB network
    for n in "$NET"/usb* "$NET"/rndis* "$NET"/ecm* "$NET"/ncm*; do
        [ -e "$n" ] && return 0
    done
    return 1
}
is_up() {  # this script's own, with its watcher
    first_line "$STATE/watch"
    [ -n "$LINE" ] && kill -0 "$LINE" 2>/dev/null || return 1
    first_line "$G/UDC"
    [ -n "$LINE" ]
}

# ---- the computer's side: its address, the DHCP server, the firewall ----

# The other interfaces' way to 192.168.$1.x (the route table, read without a process: hex, last byte first).
routed() {
    case "$1" in 15) hex=000FA8C0 ;; *) hex=0010A8C0 ;; esac
    { while read -r r_if r_to _; do
        [ "$r_to" = "$hex" ] && [ "$r_if" != "$ON" ] && return 0
    done <"$SYS/proc/net/route"; } 2>/dev/null
    return 1
}
# 192.168.15.x, as the Kindle's own USB network has it, or 192.168.16.x where the Kindle is in 192.168.15.x already.
pick_net() {
    SUBNET=15
    if routed 15 || ifconfig 2>/dev/null | grep -q '[: ]192\.168\.15\.[0-9]'; then SUBNET=16; fi
}
# rule -I|-D INTERFACE PROTOCOL PORT. iptables fails while another one is at work: tried again for a second.
rule() {
    tries=0
    until iptables "$1" INPUT -i "$2" -p "$3" --dport "$4" -j ACCEPT 2>/dev/null; do
        [ "$tries" -lt 20 ] || return 1
        nap
        tries=$((tries + STEP))
    done
}
open_port() {
    # (each is written down before it is made, so that whatever stops this script leaves the record to undo it by)
    for r in "tcp $PORT" "udp 67"; do
        echo "$1 $r" >>"$STATE/rules"
        # shellcheck disable=SC2086
        rule -I "$1" $r || say "the firewall was not opened for $r on $1"
    done
}
close_port() {
    [ -f "$STATE/rules" ] || return 0
    while read -r c_if c_proto c_port; do
        rule -D "$c_if" "$c_proto" "$c_port" </dev/null || say "the firewall's rule for $c_proto $c_port on $c_if did not go, or was not there"
    done <"$STATE/rules"
    rm -f "$STATE/rules"
}
# The DHCP server is run in the foreground of its own process and found again by the pid kept here or by its
# configuration's path: the pid file its configuration names is not written on every firmware.
start_dhcp() {
    printf 'start %s\nend %s\ninterface %s\nmax_leases 1\nlease_file %s\npidfile %s\noption subnet 255.255.255.0\noption lease 300\n' \
        "192.168.$SUBNET.200" "192.168.$SUBNET.200" "$1" "$STATE/leases" "$STATE/udhcpd.pid" >"$STATE/udhcpd.conf"
    [ "$LEASED" = 1 ] || : >"$STATE/leases"  # (one started again knows the computer's lease)
    udhcpd -f "$STATE/udhcpd.conf" </dev/null >/dev/null 2>&1 &
    DHCP=$!
    echo "$DHCP" >"$STATE/dhcp"
}
# The server has ended by itself, and is to be started again: a computer that cannot renew its lease loses its address.
# Five times at once, then every ten seconds: one that will not stay must not cost a program every second.
dhcp_died() {
    runs "$DHCP" && return 1
    DEAD=$((DEAD + 1))
    [ "$DEAD" -le 5 ] || [ $((DEAD % 10)) = 0 ]
}
dhcp_pids() {
    first_line "$STATE/dhcp"
    for p in $LINE $(pidof udhcpd 2>/dev/null); do
        case "$(command_of "$p")" in *"$STATE/udhcpd.conf"*) echo "$p" ;; esac
    done
}
stop_dhcp() {
    [ -f "$STATE/udhcpd.conf" ] || return 0
    for signal in TERM KILL; do
        i=0
        while pids=$(dhcp_pids) && [ -n "$pids" ] && [ "$i" -lt 20 ]; do
            # shellcheck disable=SC2086
            [ "$i" = 0 ] && kill "-$signal" $pids 2>/dev/null
            nap
            i=$((i + STEP))
        done
    done
    rm -f "$STATE/dhcp" "$STATE/udhcpd.conf"
    [ -z "$pids" ]
}
publish() {  # what "status" reads: the interface in use, its address, whether the computer has one too
    if [ -n "$ON" ]; then echo "$ON 192.168.$SUBNET.244 $LEASED"; else echo; fi >"$STATE/link.new"
    mv -f "$STATE/link.new" "$STATE/link"
}
# A computer is on the cable: the interface $1 (which of the two is the computer's choice) gets the address.
enter() {
    ON=""
    pick_net
    ON=$1
    LEASED=0
    ROUNDS=0
    DEAD=0
    ifconfig "$1" "192.168.$SUBNET.244" netmask 255.255.255.0 up 2>/dev/null || say "$1 took no address"
    open_port "$1"
    start_dhcp "$1"
    publish
    say "a computer is on the cable ($1)"
}
leave() {
    stop_dhcp
    close_port
    ifconfig "$ON" 0.0.0.0 2>/dev/null
    ON=""
    LEASED=0
    publish
}
# The computer has its address: the DHCP server's lease file holds more than the eight bytes of its date, or the
# Kindle has met the computer's address on the interface. The server writes the file when it is asked to (USR1),
# if not before; it is not asked in its first two seconds, before it listens to signals.
leased() {
    { while read -r a_ip _ a_flags _ _ a_if; do
        [ "$a_ip" = "192.168.$SUBNET.200" ] && [ "$a_flags" = 0x2 ] && [ "$a_if" = "$ON" ] && return 0
    done <"$SYS/proc/net/arp"; } 2>/dev/null
    ROUNDS=$((ROUNDS + 1))
    [ "$ROUNDS" -gt 2 ] || return 1
    if [ "$ROUNDS" -gt 60 ] && [ $((ROUNDS % 10)) != 0 ]; then return 1; fi  # (a computer that asks for none)
    bytes=$(wc -c <"$STATE/leases" 2>/dev/null) || bytes=0
    [ $((bytes)) -gt 8 ] && return 0
    kill -USR1 "$DHCP" 2>/dev/null
    return 1
}

# ---- the watcher ----

carrier() { first_line "$NET/$1/carrier"; [ "$LINE" = 1 ]; }
# Once a second, for as long as the adapter is up and the Grimoire that asked for it runs. While nothing changes it
# reads files and starts no program but sleep, so a pen's ink never waits for it.
watch() {
    cd /
    echo "$$" >"$STATE/watch"
    first_line "$STATE/for"
    owner=${LINE% *}
    PORT=${LINE#* }
    first_line "$STATE/interfaces"
    ON=""
    LEASED=0
    SUBNET=15
    rndis=${LINE% *}
    ecm=${LINE#* }
    while :; do
        # (one that another has taken over from, or that has been undone already, ends as it is)
        first_line "$STATE/watch"
        [ "$LINE" = "$$" ] || return 0
        why=""
        volumd_awake && why=busy
        kill -0 "$owner" 2>/dev/null || why=gone
        first_line "$G/UDC"
        [ -n "$LINE" ] || why=failed
        [ -n "$why" ] && break
        now=""
        carrier "$rndis" && now=$rndis
        carrier "$ecm" && now=$ecm
        if [ "$now" != "$ON" ] || { [ -n "$ON" ] && [ "$SUBNET" = 15 ] && routed 15; }; then
            if take_lock 2; then
                if [ -n "$ON" ]; then
                    leave
                    [ -n "$now" ] || say "the computer is off the cable"
                fi
                [ -n "$now" ] && enter "$now"
                give_lock
            fi
        elif [ -n "$ON" ] && dhcp_died; then
            if take_lock 2; then
                start_dhcp "$ON"
                give_lock
            fi
        elif [ -n "$ON" ] && [ "$LEASED" = 0 ] && leased; then
            LEASED=1
            publish
            say "the computer has its address"
        fi
        sleep "${GRIMOIRE_USB_TICK:-1}"
    done
    case "$why" in
    busy) say "the Kindle's USB service woke: giving the port back" ;;
    gone) say "Grimoire is gone: giving the port back" ;;
    *) say "the adapter is off the port: undoing the rest" ;;
    esac
    take_lock 100 force || return 1
    undo_all
    rm -f "$WHY"
    ln -s "is-$why" "$WHY" 2>/dev/null
    give_lock
}

# ---- up and down ----

# Everything back as it was, from what is there and what was written down: whatever step the run before stopped at.
# The port first (the gadget lets go of it), then the rest. Run with the lock held. It fails when the adapter does not
# come apart: the port is free then, and the record of its modules stays for the next run, which finds it to finish.
undo_all() {
    first_line "$STATE/watch"
    if [ -n "$LINE" ] && [ "$LINE" != "$$" ]; then
        case "$(command_of "$LINE")" in *"$STATE/usbnet.sh"*) kill -KILL "$LINE" 2>/dev/null ;; esac
    fi
    did=""
    if [ -d "$G" ]; then
        did=yes
        { echo "" >"$G/UDC"; } 2>/dev/null
    fi
    stop_dhcp || say "the DHCP server did not stop"
    close_port
    if [ -d "$G" ]; then
        first_line "$STATE/interfaces"
        for n in $LINE; do
            case "$n" in usb*) ifconfig "$n" down 2>/dev/null ;; esac
        done
        i=0
        while [ -d "$G" ] && [ "$i" -lt 20 ]; do
            rm -f "$G/os_desc/c.1" "$G/configs/c.1/rndis.u" "$G/configs/c.2/ecm.u" 2>/dev/null
            for d in configs/c.1/strings/0x409 configs/c.2/strings/0x409 configs/c.1 configs/c.2 functions/rndis.u \
                functions/ecm.u strings/0x409; do
                [ -d "$G/$d" ] && rmdir "$G/$d" 2>/dev/null
            done
            rmdir "$G" 2>/dev/null && break
            nap
            i=$((i + STEP))
        done
        if [ -d "$G" ]; then
            say "the adapter could not be taken apart (the port is free)"
            for f in "$STATE"/*; do
                case "$f" in "$STATE/modules" | "$STATE/interfaces") ;; *) rm -f "$f" ;; esac
            done
            return 1
        fi
    fi
    if [ -f "$STATE/modules" ]; then
        # (the ones "up" loaded, the last first; one that something else has come to use stays)
        while read -r m; do
            case "$m" in usb_f_rndis | usb_f_ecm | u_ether) rmmod "$m" </dev/null 2>/dev/null ;; esac
        done <"$STATE/modules"
    fi
    rm -rf "$STATE"
    [ -n "$did" ] && say "the USB port is as it was"
    return 0
}
# undo PID: what "down" (that pid) runs, and watches from outside for so long and no longer.
undo() {
    cd /
    take_lock 100 force && undo_all
    rm -f "$WHY"
    give_lock
    rm -f "$STOP.$1"
}
detached() {
    if command -v setsid >/dev/null 2>&1; then setsid "$@" </dev/null >/dev/null 2>&1 &
    else "$@" </dev/null >/dev/null 2>&1 &
    fi
}
down() {
    if [ -e "$G" ] || [ -e "$STATE" ] || [ -L "$LOCK" ]; then
        rm -f "$STOP.$$"
        ln -s "is-waiting" "$STOP.$$" 2>/dev/null
        detached sh "$0" undo "$$"
        clock
        began=$CLOCK
        i=0
        while [ -L "$STOP.$$" ]; do
            if [ "$i" -ge 200 ] || late "$began" 10; then
                say "undoing the USB network takes over 10 s: going on without it"
                rm -f "$STOP.$$"
                echo "state=up"
                return 1
            fi
            nap
            i=$((i + STEP))
        done
    fi
    rm -f "$WHY"
    echo "state=off"
}
status() {
    if is_up; then
        first_line "$STATE/link"
        # shellcheck disable=SC2086
        set -- $LINE
        if [ $# = 3 ]; then
            printf 'state=up\nlink=1\nlease=%s\naddress=%s\ninterface=%s\n' "$3" "$2" "$1"
        else
            printf 'state=up\nlink=0\nlease=0\n'
        fi
        first_line "$STATE/watch"
        echo "watcher=$LINE"
        return 0
    fi
    echo "state=off"
    named "$WHY"
    [ -n "$NAMED" ] && echo "reason=$NAMED"
    return 0
}
refuse() {  # refuse REASON TEXT
    say "no USB network: $2"
    printf 'state=refused\nreason=%s\n' "$1"
    exit 3
}
give_up() {  # the same, with "up" part way
    undo_all
    refuse "$@"
}
# A "down" came while this "up" was under way (one that was killed left its mark: nobody waits).
asked_down() {
    for s in "$STOP".*; do
        [ -L "$s" ] && kill -0 "${s##*.}" 2>/dev/null && return 0
    done
    return 1
}
step() {
    asked_down && give_up stopped "it was turned off while it started"
    kill -0 "$OWNER" 2>/dev/null || give_up gone "Grimoire is gone"
}
put() { { echo "$2" >"$G/$1"; } 2>/dev/null; }

# The gadget: RNDIS first, with the descriptors that give Windows its driver, then ECM for macOS and Linux, each a
# configuration of its own that the computer picks from. It has no serial number, and its names say no more than this.
build() {
    mkdir "$G" 2>/dev/null &&
        put idVendor 0x1d6b && put idProduct 0x0104 && put bcdUSB 0x0200 && put bcdDevice 0x0100 &&
        put bDeviceClass 0xEF && put bDeviceSubClass 0x02 && put bDeviceProtocol 0x01 &&
        mkdir "$G/strings/0x409" && put strings/0x409/manufacturer Grimoire && put strings/0x409/product Kindle || return 1
    for f in rndis.u ecm.u; do
        mkdir "$G/functions/$f" 2>/dev/null && put "functions/$f/host_addr" "$1" && put "functions/$f/dev_addr" "$2" || return 1
    done
    put functions/rndis.u/os_desc/interface.rndis/compatible_id RNDIS &&
        put functions/rndis.u/os_desc/interface.rndis/sub_compatible_id 5162001 || return 1
    for c in 1 2; do
        mkdir "$G/configs/c.$c" "$G/configs/c.$c/strings/0x409" 2>/dev/null && put "configs/c.$c/MaxPower" 500 || return 1
    done
    put configs/c.1/strings/0x409/configuration RNDIS && put configs/c.2/strings/0x409/configuration "CDC ECM" &&
        ln -s "$G/functions/rndis.u" "$G/configs/c.1/rndis.u" 2>/dev/null &&
        ln -s "$G/functions/ecm.u" "$G/configs/c.2/ecm.u" 2>/dev/null &&
        put os_desc/use 1 && put os_desc/b_vendor_code 0xcd && put os_desc/qw_sign MSFT100 &&
        ln -s "$G/configs/c.1" "$G/os_desc/c.1" 2>/dev/null
}

up() {
    PORT=$1
    OWNER=${2:-$PPID}
    case "$PORT" in '' | *[!0-9]* | ??????*) usage ;; esac
    case "$OWNER" in *[!0-9]*) usage ;; esac
    macs=${GRIMOIRE_USB_MAC:-}
    unset GRIMOIRE_USB_MAC
    mac='[0-9a-f][26ae]:[0-9a-f][0-9a-f]:[0-9a-f][0-9a-f]:[0-9a-f][0-9a-f]:[0-9a-f][0-9a-f]:[0-9a-f][0-9a-f]'
    # shellcheck disable=SC2254
    case "$macs" in
    $mac' '$mac) ;;
    *) refuse failed "it was given no hardware addresses for the adapter" ;;
    esac
    take_lock 200 || refuse failed "another run of this script holds it"
    if is_up; then
        first_line "$STATE/for"
        if [ "$LINE" = "$OWNER $PORT" ]; then
            status
            return 0
        fi
    fi
    # What an earlier Grimoire left (one that was killed, or whose watcher was): away with it, then start afresh.
    if [ -e "$G" ] || [ -e "$STATE" ]; then
        say "undoing what an earlier run left"
        undo_all || refuse failed "what an earlier run left is still there"
    fi
    rm -f "$WHY"
    step
    [ -d "$GADGETS" ] || refuse unsupported "this Kindle's kernel has no USB gadgets to configure"
    udc=""
    for u in "$SYS"/sys/class/udc/*; do
        if [ -e "$u" ]; then udc=${u##*/}; break; fi
    done
    [ -n "$udc" ] || refuse unsupported "this Kindle shows no USB port to use"
    # (the network first: one made through configfs has its gadget on the port too)
    other_usbnet && refuse usbnet "another USB network is there already; its address is used as it is"
    port_taken && refuse busy "the USB port is in use"
    volumd_awake && refuse busy "the Kindle's USB service (volumd) is not paused"
    rm -rf "$STATE"
    mkdir "$STATE" 2>/dev/null || refuse failed "$STATE cannot be made"
    echo "$OWNER $PORT" >"$STATE/for"
    # The modules that are not loaded yet, in the order they go again (the two adapters, then what both stand on).
    for m in usb_f_rndis usb_f_ecm u_ether; do
        [ -d "$SYS/sys/module/$m" ] || echo "$m"
    done >"$STATE/modules"
    # (one that modprobe does not find may be part of the kernel itself: whether the adapter can be made tells)
    for m in usb_f_rndis usb_f_ecm; do
        [ -d "$SYS/sys/module/$m" ] || modprobe "$m" >/dev/null 2>&1
        step
    done
    # shellcheck disable=SC2086
    build $macs || give_up unsupported "this Kindle's kernel has not the parts for the adapter"
    step
    # (looked at once more, right before the port is taken)
    port_taken && give_up busy "the USB port is in use"
    volumd_awake && give_up busy "the Kindle's USB service (volumd) is not paused"
    put UDC "$udc" || give_up busy "the USB port did not take the adapter"
    first_line "$G/functions/rndis.u/ifname"
    rndis=$LINE
    first_line "$G/functions/ecm.u/ifname"
    ecm=$LINE
    echo "$rndis $ecm" >"$STATE/interfaces"
    for n in "$rndis" "$ecm"; do
        if [ -z "$n" ] || [ ! -e "$NET/$n" ]; then give_up failed "the adapter has no interface"; fi
        ifconfig "$n" up 2>/dev/null || give_up failed "$n does not come up"  # (it tells of a computer only while up)
    done
    step
    # The watcher runs from a copy in memory, so that it holds nothing of the Kindle's storage open.
    cp "$0" "$STATE/usbnet.sh" 2>/dev/null || give_up failed "the watcher could not be copied"
    detached sh "$STATE/usbnet.sh" watch
    i=0
    until [ -s "$STATE/watch" ]; do  # (it writes its pid first of all)
        [ "$i" -lt 60 ] || give_up failed "the watcher did not start"
        nap
        i=$((i + STEP))
    done
    say "the USB port is a network adapter for a computer now (RNDIS $rndis, ECM $ecm)"
    first_line "$STATE/watch"
    printf 'state=up\nlink=0\nlease=0\nwatcher=%s\n' "$LINE"
    give_lock
}

usage() { echo "usage: usbnet.sh up PORT [PID]|down|status|stop-owned" >&2; exit 2; }
main() {
    case "${1:-}" in
    up) up "${2:-}" "${3:-}" ;;
    down | stop-owned) down ;;
    status) status ;;
    watch) watch ;;
    undo) undo "${2:-0}" ;;
    *) usage ;;
    esac
}
main "$@"; exit
