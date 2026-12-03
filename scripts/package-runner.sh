#!/bin/sh
set -eu

repo_dir=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
target=${1:-$(rustc -vV | sed -n 's/^host: //p')}
out_dir=${2:-"$repo_dir/dist"}

case "$target" in
    *[!A-Za-z0-9._-]*|'')
        echo "invalid Rust target: $target" >&2
        exit 2
        ;;
esac

host=$(rustc -vV | sed -n 's/^host: //p')
if [ "$target" != "$host" ]; then
    echo "package-runner.sh packages a native binary; host is $host, target is $target" >&2
    exit 2
fi

mkdir -p "$out_dir"
stage=$(mktemp -d "${TMPDIR:-/tmp}/canonical-rule-engine-package.XXXXXX")
trap 'rm -rf "$stage"' EXIT HUP INT TERM

(cd "$repo_dir" && cargo build --locked --release --package canonical-rule-engine-runner --target "$target")

binary_name="canonical-rule-engine-runner-$target"
binary_source="$repo_dir/target/$target/release/canonical-rule-engine-runner"
binary_target="$stage/$binary_name"
cp "$binary_source" "$binary_target"
chmod 755 "$binary_target"
binary_sha=$(shasum -a 256 "$binary_target" | awk '{print $1}')
conformance_name="conformance-v1.json"
cp "$repo_dir/conformance/v1.json" "$stage/$conformance_name"
conformance_sha=$(shasum -a 256 "$stage/$conformance_name" | awk '{print $1}')

identity=$(printf '%s\n' '{"operation":"handshake","protocol_version":1}' | "$binary_target")
printf '%s\n' "$identity" | jq -e '.status == "ok"' >/dev/null
printf '%s\n' "$identity" | jq --arg target "$target" \
    --arg binary "$binary_name" --arg sha256 "$binary_sha" \
    --arg conformance "$conformance_name" --arg conformance_sha256 "$conformance_sha" \
    '{formatVersion: 1,
      engine: .value.engine_id,
      contractVersion: .value.engine_contract_version,
      schemaVersion: .value.rule_schema_version,
      protocolVersion: .value.protocol_version,
      coreRelease: .value.core_release_id,
      target: $target,
      binary: $binary,
      sha256: $sha256,
      conformance: $conformance,
      conformanceSha256: $conformance_sha256}' > "$stage/manifest.json"

# ZIP starts at 1980. Fixed mtimes, stable file order and -X remove host metadata.
touch -t 198001010000 "$binary_target" "$stage/$conformance_name" "$stage/manifest.json"
archive_name="canonical-rule-engine-runner-0.1.0-$target.zip"
archive="$out_dir/$archive_name"
rm -f "$archive" "$archive.sha256"
(cd "$stage" && COPYFILE_DISABLE=1 zip -X -q "$archive" \
    manifest.json "$conformance_name" "$binary_name")
(cd "$out_dir" && shasum -a 256 "$archive_name" > "$archive_name.sha256")

printf '%s\n' "$archive"
printf '%s\n' "$archive.sha256"
