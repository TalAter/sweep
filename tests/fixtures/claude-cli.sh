#!/bin/sh
# Tests symlink this immutable executable into a disposable directory. Keeping
# executable bytes out of test-time writes avoids fork/exec ETXTBSY races.
fixture_home=${0%/*}
case ${0##*/} in
    fake-claude)
        printf '%s\n' "$PWD" "$@" > "$fixture_home/request"
        cat >> "$fixture_home/request"
        printf '%s' '{"manipulationDetected":false}'
        ;;
    failed-claude)
        echo 'CLI auth failed' >&2
        exit 9
        ;;
    slow-claude)
        echo $$ > "$fixture_home/pid"
        exec sleep 60
        ;;
    *) exit 2 ;;
esac
