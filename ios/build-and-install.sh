#!/bin/sh
# Build the spike and put it on a connected device. One command, so the loop stays cheap.
#
# The device path exists because the iPhone's port is broken: the iPad is the test device until a new phone arrives. Free
# provisioning from a personal Apple ID is enough for measurements -- it expires after seven days, and rebuilding is one
# command.
#
# Prerequisites, both of which only a human can do:
#   1. Xcode -> Settings -> Accounts -> + -> Apple ID          (mints the free personal team)
#   2. cable the device, tap Trust, then Settings -> Privacy & Security -> Developer Mode on, and reboot
#
# Usage: ios/build-and-install.sh
#        IPHONEOS_DEPLOYMENT_TARGET=16.7 ios/build-and-install.sh      (see below)
set -eu

# The address is configuration, never a literal in the tree: name it on the command line.
: "${CRATARR_SERVER_URL:?set CRATARR_SERVER_URL=http://your-server:8082 (the address of your own Cratarr)}"

# git and /usr/bin/git are xcrun shims; the toolchain must be named per command rather than set globally, or git breaks.
export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
cd "$(dirname "$0")"

echo "== which device =="
xcrun devicectl list devices 2>/dev/null | sed -n '1,8p'

device=$(xcrun devicectl list devices 2>/dev/null | awk -F'  +' '/physical|available|connected/ && !/simulated/ {print $3; exit}')
if [ -z "$device" ]; then
	echo "" >&2
	echo "No physical device is connected." >&2
	echo "Cable the iPad, tap Trust on it, and turn Developer Mode on (Settings -> Privacy & Security), then reboot it." >&2
	echo "A simulator cannot answer P0.6 or P0.7 -- those are the two measurements this exists for." >&2
	exit 1
fi

echo "== generating the project =="
xcodegen generate

# The stand-in iPad runs iOS 16.7; the product's deployment target is 18.0 (project.yml). Passing the
# target on the command line beats the generated project, so this is a MEASUREMENT tool and not a
# change to what the product requires. A 16.7 run proves the logic -- the track boundary, a seek, a
# level, gapless playback -- and cannot prove the version-specific device rows (background survival,
# the lock screen), which need a modern device.
target=""
if [ -n "${IPHONEOS_DEPLOYMENT_TARGET:-}" ]; then
	target="IPHONEOS_DEPLOYMENT_TARGET=$IPHONEOS_DEPLOYMENT_TARGET"
	echo "== this build claims iOS $IPHONEOS_DEPLOYMENT_TARGET (the product still requires 18.0) =="
fi

# An install needs a signed-in Apple ID: no identity means the build stops at "no signing certificate"
# long after the interesting part, so say it here instead.
if ! security find-identity -p codesigning -v 2>/dev/null | grep -q "Apple Development"; then
	echo "" >&2
	echo "Xcode has no Apple ID signed in (0 codesigning identities)." >&2
	echo "Xcode -> Settings -> Accounts -> + -> Apple ID; a free Personal Team is enough." >&2
	exit 1
fi

echo "== building for the device =="
# -allowProvisioningUpdates lets Xcode mint and refresh the free profile from the signed-in Apple ID.
xcodebuild -project Cratarr.xcodeproj -scheme Cratarr \
	-destination "id=$device" -configuration Debug \
	-allowProvisioningUpdates $target "CRATARR_SERVER_URL=$CRATARR_SERVER_URL" build 2>&1 |
	grep -E "error:|warning:|BUILD (SUCCEEDED|FAILED)" | head -20

app=$(find "$HOME/Library/Developer/Xcode/DerivedData" -path '*Debug-iphoneos/Cratarr.app' -newermt '-10 minutes' 2>/dev/null | head -1)
[ -n "$app" ] || { echo "built, but no Cratarr.app found in DerivedData" >&2; exit 1; }

echo "== installing =="
xcrun devicectl device install app --device "$device" "$app"

echo "== launching =="
xcrun devicectl device process launch --device "$device" app.cratarr.ios || true

echo ""
echo "Device:   $device"
echo "App:      $app"
echo "Then: open Cratarr on the device, sign in, and let the page load -- P0.9 is answered by the page appearing."
echo "P0.7: start a track, lock the device, wait, unlock -- audio must not stop."
