# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

snapshot_apt() {
    apt-get -o Dir::Etc::sourcelist=/tmp/blender-fixtures.sources \
        -o Dir::Etc::sourceparts=- \
        -o Acquire::https::CaInfo=/tmp/runner-ca-certificates.crt \
        -o Acquire::https::Timeout=30 -o Acquire::Retries=2 \
        -o APT::Color=0 "$@"
}

transient_snapshot_failure() {
    awk '
        /^E: Failed to fetch https:\/\/snapshot[.]debian[.]org\/[^[:space:]]+[[:space:]]+/ {
            sub(/^E: Failed to fetch [^[:space:]]+[[:space:]]+/, "")
            if (/^Error reading from server[.] Remote end closed connection([[:space:]]|$)/ ||
                /^(Connection reset by peer|Connection timed out|Temporary failure resolving)([[:space:]]|$)/ ||
                /^(502|503|504)[[:space:]]/) transient = 1
            else fatal = 1
            next
        }
        /^E: Unable to fetch some archives,/ { next }
        /^[EW]:/ { fatal = 1 }
        END { exit !(transient && !fatal) }
    ' "$1"
}

# Run in the APT archive directory so a fresh transfer can reuse complete packages.
install_snapshot() {
    export LC_ALL=C DEBIAN_FRONTEND=noninteractive
    snapshot_apt update --error-on=any || return $?
    attempt=1
    maximum=3
    while :; do
        echo "Debian snapshot package download $attempt/$maximum"
        status=0
        snapshot_apt install --download-only -y --no-install-recommends "$@" 2>fetch.err || status=$?
        cat fetch.err >&2 || return $?
        if [ "$status" -eq 0 ]; then break; fi
        if [ "$status" -ne 100 ] || [ "$attempt" -ge "$maximum" ] || ! transient_snapshot_failure fetch.err; then
            return "$status"
        fi
        rm -f ./partial/*.deb || return $?
        delay=$((20 * attempt))
        echo "Interrupted Debian snapshot transfer. Retrying in ${delay}s." >&2
        sleep "$delay" || return $?
        attempt=$((attempt + 1))
    done
    rm -f fetch.err || return $?
    snapshot_apt install --no-download -y --no-install-recommends "$@"
}
