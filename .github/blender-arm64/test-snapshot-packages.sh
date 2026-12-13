#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

set -eu
. "$(dirname "$0")/snapshot-packages.sh"
work=$(mktemp -d "$1/blender-fetch.XXXXXXXX")

sleep() {
    trace="$trace wait-$1"
}

snapshot_apt() {
    case "$*" in
        'update --error-on=any')
            trace=update
            if [ "$scenario" = index ]; then return 100; fi
            ;;
        'install --no-download -y --no-install-recommends fixture=1 helper')
            trace="$trace install"
            if [ "$scenario" = install ]; then return 100; fi
            ;;
        'install --download-only -y --no-install-recommends fixture=1 helper')
            trace="$trace download"
            if [ "$downloads" -gt 0 ]; then
                [ -f complete.deb ] && [ ! -e partial/interrupted.deb ] || return 81
                if [ "$scenario" = recover ]; then return 0; fi
            fi
            downloads=$((downloads + 1))
            touch complete.deb partial/interrupted.deb || return 82
            url=https://snapshot.debian.org/file/fixture/package_arm64.deb
            case "$scenario" in
                success|install) return 0 ;;
                hash) echo "E: Failed to fetch $url  Hash Sum mismatch" >&2 ;;
                missing) echo "E: Failed to fetch $url  404 Not Found" >&2 ;;
                unavailable) echo "E: Failed to fetch $url  503 Service Unavailable" >&2 ;;
                unknown) echo "E: Failed to fetch $url  Unclassified error" >&2 ;;
                *)
                    echo "E: Failed to fetch $url  Error reading from server. Remote end closed connection [IP: 192.0.2.1 443]" >&2
                    if [ "$scenario" = mixed ]; then echo 'E: The repository is not signed.' >&2; fi
                    ;;
            esac
            echo 'E: Unable to fetch some archives, maybe run apt update or try with --fix-missing?' >&2
            return 100
            ;;
        *) return 83 ;;
    esac
}

check() (
    scenario=$1
    trace=''
    downloads=0
    mkdir -p "$work/$scenario/partial"
    cd "$work/$scenario"
    result=0
    install_snapshot fixture=1 helper >output 2>&1 || result=$?
    if [ "$result" -ne "$2" ] || [ "$trace" != "$3" ]; then
        cat output >&2
        echo "$scenario returned $result after '$trace', expected $2 after '$3'" >&2
        exit 1
    fi
    if [ "$scenario" = exhausted ] || [ "$scenario" = recover ]; then
        grep -q 'Remote end closed connection' output
    fi
)

check success 0 'update download install'
check recover 0 'update download wait-20 download install'
check exhausted 100 'update download wait-20 download wait-40 download'
check unavailable 100 'update download wait-20 download wait-40 download'
check hash 100 'update download'
check missing 100 'update download'
check unknown 100 'update download'
check mixed 100 'update download'
check index 100 'update'
check install 100 'update download install'
echo 'Debian snapshot download regression tests passed.'
