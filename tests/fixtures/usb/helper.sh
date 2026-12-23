#!/bin/sh
# Scenario-only USB cable, private to the synthetic data root (kindle/app/usbnet.sh's verbs and report). FAKE_USB is
# what each "up" in turn comes to, separated by commas, the last one kept from then on: waiting, connecting or connected
# (a computer on the cable), busy, usbnet, unsupported or failed (refused), woke (the Kindle's USB service takes the port
# back once it is up). Every call is written down in usb-calls, without the hardware addresses.
set -eu
calls=$GRIMOIRE_ROOT/usb-calls
echo "$1" >>"$calls"
turn=$(grep -cx up "$calls") || turn=1
word=$(echo "${FAKE_USB:-connected}" | tr , '\n' | sed -n "1,${turn}p" | tail -n 1)
case "$1" in
down) echo state=off ;;
up | status)
    case "$1 $word" in
    'up busy' | 'up usbnet' | 'up unsupported' | 'up failed') printf 'state=refused\nreason=%s\n' "$word" ;;
    'up '* | 'status waiting') printf 'state=up\nlink=0\nlease=0\n' ;;
    'status connecting') printf 'state=up\nlink=1\nlease=0\naddress=192.168.15.244\ninterface=usb1\n' ;;
    'status connected') printf 'state=up\nlink=1\nlease=1\naddress=192.168.15.244\ninterface=usb1\n' ;;
    *) printf 'state=off\nreason=busy\n' ;;
    esac
    ;;
*) exit 2 ;;
esac
