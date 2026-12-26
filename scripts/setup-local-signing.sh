#!/usr/bin/env bash
set -euo pipefail

CERT_NAME="${1:-Work Browser Local Dev}"
KEYCHAIN="$HOME/Library/Keychains/login.keychain-db"

if security find-identity -v -p codesigning "$KEYCHAIN" 2>/dev/null | grep -q "\"${CERT_NAME}\""; then
  echo "Code signing identity '${CERT_NAME}' is already installed and valid."
  exit 0
fi

TMPDIR="$(mktemp -d)"
trap 'rm -rf "$TMPDIR"' EXIT

cat > "$TMPDIR/openssl.cnf" <<EOF
[req]
distinguished_name = dn
x509_extensions = codesign
prompt = no

[dn]
CN = ${CERT_NAME}

[codesign]
basicConstraints = critical, CA:FALSE
keyUsage = critical, digitalSignature
extendedKeyUsage = critical, codeSigning
EOF

echo "Generating 10-year self-signed code signing certificate '${CERT_NAME}'..."
openssl req -x509 -newkey rsa:2048 -nodes -days 3650 \
  -config "$TMPDIR/openssl.cnf" \
  -keyout "$TMPDIR/cert.key" \
  -out "$TMPDIR/cert.crt"

PASS="$(openssl rand -hex 24)"

PKCS12_ARGS=(-export -in "$TMPDIR/cert.crt" -inkey "$TMPDIR/cert.key" -out "$TMPDIR/cert.p12" -passout "pass:${PASS}")
if openssl pkcs12 -help 2>&1 | grep -q -- '-legacy'; then
  PKCS12_ARGS=(-legacy "${PKCS12_ARGS[@]}")
fi

openssl pkcs12 "${PKCS12_ARGS[@]}"

echo "Importing certificate into login keychain..."
security import "$TMPDIR/cert.p12" \
  -k "$KEYCHAIN" \
  -P "$PASS" \
  -T /usr/bin/codesign \
  -T /usr/bin/security

echo "Adding user-level trust for code signing (macOS may prompt for your password or Touch ID)..."
security add-trusted-cert -r trustRoot -p codeSign -k "$KEYCHAIN" "$TMPDIR/cert.crt"

echo "Verifying code signing identity..."
if security find-identity -v -p codesigning "$KEYCHAIN" | grep -q "\"${CERT_NAME}\""; then
  echo "Success: '${CERT_NAME}' is ready for local code signing."
else
  echo "Error: '${CERT_NAME}' did not appear as a valid code signing identity." >&2
  security find-identity -v -p codesigning "$KEYCHAIN" >&2 || true
  exit 1
fi
