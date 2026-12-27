#!/bin/bash
# Writes the two signing keys from the environment into a folder, after a look at whether each is the right one. It says
# which one isn't and never what is in it: UPDATE_KEY=... APK_KEY=... keys.sh FOLDER
# UPDATE_KEY is the text of update.pem, APK_KEY is key.pk8 as base64. Lines with BEGIN and END may be there or not.
set -euo pipefail
umask 077; mkdir -p "$1"
plain() { grep -v -e ----- | tr -d '[:space:]'; }
wrong() { echo "::error::$1"; bad=1; }
bad=
[ -n "${UPDATE_KEY:-}" ] || wrong "UPDATE_KEY isn't there, in Settings, Environments, release"
[ -n "${APK_KEY:-}" ] || wrong "APK_KEY isn't there, in Settings, Environments, release"
[ -z "$bad" ] || exit 1
{ echo "-----BEGIN PRIVATE KEY-----"; printf '%s\n' "$UPDATE_KEY" | plain || true; echo; echo "-----END PRIVATE KEY-----"; } > "$1/update.pem"
printf '%s\n' "$APK_KEY" | plain | base64 -d > "$1/key.pk8" 2> /dev/null || true
pub=$(openssl pkey -in "$1/update.pem" -pubout -outform DER 2> /dev/null | tail -c 32 | od -An -v -tx1 | tr -d ' \n') || pub=
[ -n "$pub" ] && [ "$pub" = "$(cat os/update-key.pub)" ] && echo "UPDATE_KEY belongs to os/update-key.pub" || wrong "UPDATE_KEY doesn't belong to os/update-key.pub, the one that Car Things trust"
pub=$(openssl pkey -inform DER -in "$1/key.pk8" -pubout 2> /dev/null) || pub=
[ -n "$pub" ] && [ "$pub" = "$(openssl x509 -in phone/release.crt -noout -pubkey)" ] && echo "APK_KEY belongs to phone/release.crt" || wrong "APK_KEY doesn't belong to phone/release.crt, the one that phones trust"
[ -z "$bad" ]
