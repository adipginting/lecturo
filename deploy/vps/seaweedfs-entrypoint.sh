#!/bin/sh
# Render the SeaweedFS S3 credentials file from the Compose environment and
# start the master + filer + S3 gateway. Keeps BLOB_ACCESS_KEY/SECRET_KEY in
# one place (.env) instead of a checked-in JSON file.
set -eu

: "${BLOB_ACCESS_KEY:?BLOB_ACCESS_KEY is required}"
: "${BLOB_SECRET_KEY:?BLOB_SECRET_KEY is required}"

# Keep the JSON heredoc safe: generated credentials should be URL/env-safe.
case "$BLOB_ACCESS_KEY" in
  ''|*[!A-Za-z0-9._~-]*)
    echo "seaweedfs: BLOB_ACCESS_KEY must use only A-Z a-z 0-9 . _ ~ -" >&2
    exit 1
    ;;
esac
case "$BLOB_SECRET_KEY" in
  ''|*[!A-Za-z0-9._~-]*)
    echo "seaweedfs: BLOB_SECRET_KEY must use only A-Z a-z 0-9 . _ ~ -" >&2
    exit 1
    ;;
esac

mkdir -p /etc/seaweedfs
cat > /etc/seaweedfs/s3.json <<EOF
{
  "identities": [
    {
      "name": "lecturo",
      "credentials": [
        { "accessKey": "${BLOB_ACCESS_KEY}", "secretKey": "${BLOB_SECRET_KEY}" }
      ],
      "actions": ["Admin", "Read", "Write", "List", "Tagging"]
    }
  ]
}
EOF

exec weed server \
  -s3 \
  -s3.config=/etc/seaweedfs/s3.json \
  -s3.port=8333 \
  -dir=/data
