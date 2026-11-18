#!/usr/bin/env bash
set -e # Exit if one of commands exit with non-zero exit code
set -u # Treat unset variables and parameters other than the special parameters ‘@’ or ‘*’ as an error
set -o pipefail # Any command failed in the pipe fails the whole pipe
# set -x # Print shell commands as they are executed (or you can try -v which is less verbose)
cd "$(dirname "$0")"

for size in 16 32 48 128; do
    rsvg-convert -w "$size" -h "$size" icon.svg -o "extension/icons/icon-$size.png"
done

# Apple's macOS app icon grid: a 824x824 rounded rectangle centered on a 1024x1024 canvas
{
    cat <<'EOF'
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">
  <defs>
    <linearGradient id="background" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#ffffff"/>
      <stop offset="1" stop-color="#e5e7eb"/>
    </linearGradient>
    <filter id="shadow" x="-10%" y="-10%" width="120%" height="130%">
      <feDropShadow dx="0" dy="10" stdDeviation="12" flood-color="#000000" flood-opacity="0.3"/>
    </filter>
  </defs>
  <rect x="100" y="100" width="824" height="824" rx="185" fill="url(#background)" filter="url(#shadow)"/>
EOF
    sed 's/<svg /<svg x="232" y="232" width="560" height="560" /' icon.svg
    echo '</svg>'
} | rsvg-convert -w 512 -h 512 -o src/gui/macos-icon.png
