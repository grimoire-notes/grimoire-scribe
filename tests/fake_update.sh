#!/bin/sh
# Stands in for kindle/app/update.sh in scenarios (tests/scenarios/u_update_*.qs): check says KPM is
# there (status 0), or fails with $FAKE_UPDATE_FAIL as its status (update.sh's 3 or 4). What the channel
# offers is then the signed release tests/update-curl/curl serves (tests/update_feed.py writes it).
case "${1:-}" in
check)
    [ -n "${FAKE_UPDATE_FAIL:-}" ] && exit "$FAKE_UPDATE_FAIL"
    sleep 0.3
    exit 0
    ;;
esac
exit 2
