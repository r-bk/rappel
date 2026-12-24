#!/bin/sh
set -eu

RELEASE=
SLUG=r-bk/rappel
REPO=https://github.com/$SLUG

say() {
    printf 'rappel: %s\n' "$*" >&2
}

fail() {
    say "$@"
    exit 1
}

banner() {
    [ -t 2 ] || return 0
    cat >&2 <<'EOF'

  ==========================================
         |                          |
    .----+--------------------------+----.
    |                               _    |
    |    _ __ __ _ _ __  _ __   ___| |   |
    |   | '__/ _` | '_ \| '_ \ / _ \ |   |
    |   | | | (_| | |_) | |_) |  __/ |   |
    |   |_|  \__,_| .__/| .__/ \___|_|   |
    |  >_         |_|   |_|              |
    '------------------------------------'

EOF
}

fetch() {
    curl=$(command -v curl || :)
    lacks="the install needs curl or wget"
    case $curl in
    */snap/*)
        curl=
        lacks="the curl of snap cannot write to $dir; install wget, or curl with apt"
        ;;
    esac
    if [ -n "$curl" ]; then
        curl --proto '=https' --tlsv1.2 -fsSL -o "$2" "$1"
    elif command -v wget >/dev/null 2>&1; then
        wget -nv -O "$2" "$1"
    else
        fail "$lacks"
    fi
}

main() {
    verify=
    for arg; do
        shift
        case $arg in
        --verify-attestation) verify=1 ;;
        *) set -- "$@" "$arg" ;;
        esac
    done
    [ -n "$RELEASE" ] || fail "this script names no release; run the one of a release from $REPO/releases"
    [ "$(uname -s)" = Linux ] || fail "rappel runs on Linux alone"
    machine=$(uname -m)
    [ "$machine" = x86_64 ] || fail "rappel has a build for x86_64 alone, and this machine is $machine"
    [ "$(id -u)" != 0 ] || fail "run the install as the user who uses rappel, not as root"
    [ -z "$verify" ] || command -v gh >/dev/null 2>&1 ||
        fail "--verify-attestation needs gh, the GitHub CLI"
    banner
    name="rappel-$RELEASE-x86_64-linux"
    archive="$name.tar.gz"
    url="$REPO/releases/download/$RELEASE"
    dir=$(mktemp -d)
    trap 'rm -rf "$dir"' EXIT
    trap 'exit 1' HUP INT TERM
    fetch "$url/$archive" "$dir/$archive"
    fetch "$url/SHA256SUMS" "$dir/SHA256SUMS"
    (
        cd "$dir"
        awk -v file="$archive" '$2 == file' SHA256SUMS | sha256sum -c --quiet -
    ) || fail "$archive does not match its sum in SHA256SUMS"
    if [ -n "$verify" ]; then
        gh attestation verify "$dir/$archive" -R "$SLUG" \
            --signer-workflow "$SLUG/.github/workflows/release.yml" \
            --source-ref "refs/tags/$RELEASE" </dev/null ||
            fail "cannot verify that the release workflow built $archive from $RELEASE"
    fi
    tar -xzf "$dir/$archive" -C "$dir"
    "$dir/$name/rappel" version </dev/null >/dev/null ||
        fail "the binary does not run from $dir; rappel needs a system as new as Ubuntu 26.04, and a TMPDIR that is not mounted noexec"
    "$dir/$name/rappel" install "$@" </dev/null
}

main "$@"
