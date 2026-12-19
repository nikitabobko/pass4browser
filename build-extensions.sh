#!/usr/bin/env bash
set -e # Exit if one of commands exit with non-zero exit code
set -u # Treat unset variables and parameters other than the special parameters ‘@’ or ‘*’ as an error
set -o pipefail # Any command failed in the pipe fails the whole pipe
# set -x # Print shell commands as they are executed (or you can try -v which is less verbose)
cd "$(dirname "$0")"

build_version=""
while test $# -gt 0; do
    case $1 in
        --build-version) build_version="$2"; shift 2;;
        *) echo "Unknown option $1" > /dev/stderr; exit 1 ;;
    esac
done

if test -z "$build_version"; then echo "--build-version is mandatory" > /dev/stderr; exit 1; fi

for browser in chrome firefox; do
    out="./.$browser-extension"
    rm -rf "$out"
    mkdir -p "$out"
    cp -R extension/. "$out"
    rm "$out"/manifest.*.json

    sed -e "s/\"version\": \"0.0.0\",/\"version\": \"${build_version}\",/" -e "/^  \"key\": /d" ./extension/manifest.$browser.json > "$out/manifest.json"

    cd "$out"
    zip -r pass4browser.zip ./* > /dev/null
    realpath pass4browser.zip
    cd - > /dev/null
done
