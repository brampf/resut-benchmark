#!/bin/sh
# Reviewer-only Siliconed qualification. All provider output is treated as data.
set -u
umask 077
export LC_ALL=C

die() {
    result=$*
    exit 1
}

if [ "${RESUT_BENCH_REAL:-}" != 1 ] || [ "$#" -ne 1 ]; then
    printf 'Usage: RESUT_BENCH_REAL=1 %s artifacts/m9/NEW-DIRECTORY\n' "$0" >&2
    exit 2
fi
root=$(cd -P -- "$(dirname -- "$0")/../.." && pwd -P) || exit 2
case "$1" in
    "$root"/artifacts/m9/*) leaf=${1#"$root"/artifacts/m9/} ;;
    artifacts/m9/*) leaf=${1#artifacts/m9/} ;;
    *) printf 'Use a fresh direct child of artifacts/m9/.\n' >&2; exit 2 ;;
esac
case "$leaf" in
    ''|.*|*[!a-zA-Z0-9._-]*) printf 'Invalid evidence directory name.\n' >&2; exit 2 ;;
esac
if [ -L "$root/artifacts" ] || [ -L "$root/artifacts/m9" ]; then
    printf 'Evidence parents must be ordinary directories.\n' >&2
    exit 2
fi
out="$root/artifacts/m9/$leaf"
mkdir -p "$root/artifacts/m9" && mkdir "$out" || exit 2

capture() (
    label=$1
    shift
    printf '%s\n' "$@" > "$out/$label.argv" || return 1
    status=0
    "$@" > "$out/$label.stdout" 2> "$out/$label.stderr" || status=$?
    printf '%s\n' "$status" > "$out/$label.exit" || return 1
    return "$status"
)

require() {
    capture "$@" || die "Failed: $1 (see evidence)"
}

# The production path is fixed to the bundled helper recorded by G2. Tests
# redirect both the bundle and Library together and never touch the user's data.
if [ -n "${M9_TEST_ROOT:-}" ]; then
    test_root=$(cd -P -- "$M9_TEST_ROOT" && pwd -P) || exit 2
    case "$test_root" in /private/tmp/*) ;; *) exit 2 ;; esac
    app="$test_root/Siliconed.app"
    library="$test_root/Library"
    lock="$test_root/gpu.lock"
else
    PATH=/usr/bin:/bin:/usr/sbin:/sbin
    export PATH
    app=/Applications/Siliconed.app
    library="$HOME/Library"
    lock="$root/../logs/gpu.lock"
fi
helper="$app/Contents/Helpers/silicontrol"
state="$root/drafts/m9/state-metadata.pl"
result='Interrupted or stopped during setup'
generation='not submitted'
baseline_ready=no
reported_ready=no
writes='not surveyed'
signal_seen=no

survey() (
    label=$1
    shift
    capture "$label" perl "$state" snapshot "$library" "$bundle_id" "$@"
)

record_diff() (
    label=$1
    shift
    status=0
    capture "$label" perl "$state" diff "$@" || status=$?
    case "$status" in
        0) return 0 ;;
        3) return 3 ;;
        *) return 1 ;;
    esac
)

finish() {
    status=$?
    trap - EXIT
    trap '' INT TERM HUP
    if [ "$baseline_ready" = yes ]; then
        writes='app-state survey incomplete'
        if survey state-after-core; then
            diff_rc=0
            record_diff state-diff-core "$out/state-before-core.stdout" \
                "$out/state-after-core.stdout" || diff_rc=$?
            case "$diff_rc" in
                0) writes='no outside-container changes detected in core survey' ;;
                3) writes='outside-container changes detected'; status=1 ;;
                *) status=1 ;;
            esac
        else
            status=1
        fi
    fi
    if [ "$reported_ready" = yes ]; then
        set --
        while IFS= read -r reviewed_path; do
            [ -z "$reviewed_path" ] || set -- "$@" "$reviewed_path"
        done < "$out/reported-paths.txt"
        if survey state-after-reported "$@"; then
            diff_rc=0
            record_diff state-diff-reported "$out/state-before-reported.stdout" \
                "$out/state-after-reported.stdout" || diff_rc=$?
            case "$diff_rc" in
                0) ;;
                3) writes='outside-container changes detected'; status=1 ;;
                *) writes='reported app-state diff incomplete'; status=1 ;;
            esac
        else
            writes='reported app-state survey incomplete'
            status=1
        fi
    fi
    printf 'M9 probe: %s\nGeneration: %s\nApp state: %s\nEvidence: %s\n' \
        "$result" "$generation" "$writes" "$out" > "$out/summary.txt"
    cat "$out/summary.txt"
    exit "$status"
}
trap 'finish' EXIT
trap 'signal_seen=yes' INT TERM HUP
set --

# Open read-only, never create or replace the shared inode. The shell retains
# fd 9 until all post-run evidence is collected.
if [ ! -f "$lock" ] || [ -L "$lock" ]; then
    die 'Existing workspace GPU lock is unavailable'
fi
exec 9< "$lock"
require gpu-lock lockf -s -t 0 9
require probe-date date -u '+%Y-%m-%dT%H:%M:%SZ'
require macos sw_vers
require hardware sysctl -n hw.model hw.memsize
require tooling jq --version

plist="$app/Contents/Info.plist"
for key in CFBundleIdentifier CFBundleExecutable CFBundleShortVersionString CFBundleVersion; do
    require "$key" plutil -extract "$key" raw -o - "$plist"
done
bundle_id=$(cat "$out/CFBundleIdentifier.stdout")
executable=$(cat "$out/CFBundleExecutable.stdout")
case "$bundle_id" in ''|.*|*[!a-zA-Z0-9.-]*) die 'Invalid bundle identifier' ;; esac
case "$executable" in ''|.*|*[!a-zA-Z0-9_-]*) die 'Invalid bundle executable name' ;; esac
require app-sha256 shasum -a 256 "$app/Contents/MacOS/$executable"
require helper-sha256 shasum -a 256 "$helper"
compare_identity() (
    name=$1 actual=$2 expected=$3
    comparison=matches
    [ "$actual" = "$expected" ] || comparison=differs
    printf '%s\t%s\t%s\t%s\n' "$name" "$actual" "$expected" "$comparison"
)
{
    printf 'field\tinstalled\tG2\tcomparison\n'
    compare_identity version "$(cat "$out/CFBundleShortVersionString.stdout")" 0.34
    compare_identity build "$(cat "$out/CFBundleVersion.stdout")" 567
    compare_identity app-sha256 "$(cut -d ' ' -f 1 "$out/app-sha256.stdout")" \
        cef569439facc091f572722b1c9b575ccc469f63dcb6f8a571965e71095c22a9
    compare_identity helper-sha256 "$(cut -d ' ' -f 1 "$out/helper-sha256.stdout")" \
        4184646bb1bc685eef21f7c2311c5c280d7806a4ec59aaaa1ebc77828845ef1f
} > "$out/identity.tsv"

confirm() {
    label=$1
    shift
    printf '%s\nType yes to continue: ' "$*" >&2
    IFS= read -r answer || die "No reviewer confirmation: $label"
    printf '%s\n' "$answer" > "$out/$label.confirmation"
    [ "$answer" = yes ] && [ "$signal_seen" = no ] || die "Reviewer stopped: $label"
}

provider_json() {
    label=$1
    shift
    [ "$signal_seen" = no ] || die "Interrupted before $label"
    require "$label" "$helper" "$@"
    require "$label-verdict" jq -es 'length > 0 and (last | .ok == true)' \
        "$out/$label.stdout"
}

census() {
    capture "$1-ps" ps -axww -o pid= -o ppid= -o pcpu= -o comm= || return 1
    capture "$1-matches" awk -v app="$executable" '
        /^ *[0-9]+ +[0-9]+ +[0-9.]+ +/ {
            name=$0
            sub(/^ *[0-9]+ +[0-9]+ +[0-9.]+ +/, "", name)
            sub(/^.*\//, "", name)
            if (name == app || name == "silicore-worker" || name == "silicontrol") print
        }
    ' "$out/$1-ps.stdout"
}

cpu_screen() {
    prefix=$1
    for sample in 1 2 3; do
        census "$prefix-$sample" || die 'Process census failed'
        require "$prefix-$sample-idle" awk '
            $3 > 10 && $0 ~ /(^|[ \/])silicore-worker$/ { print; busy=1 }
            END { exit busy }
        ' "$out/$prefix-$sample-matches.stdout"
        [ "$sample" = 3 ] || require "$prefix-$sample-delay" sleep 1
    done
}

cpu_screen busy-before-contact
for topic in status library models add contract cancel; do
    require "help-$topic" "$helper" help "$topic"
done
cat "$out/identity.tsv" "$out/help-status.stdout" "$out/help-library.stdout"
confirm scope 'Confirm direct user approval, a quiet Lamadu window, local compute, and that existing settings and paths allow this run with app-state writes confined to its container. Confirm the current help still documents read-only status and bare library, and the G2 models/add contract. Stop if any point is unknown.'
# status can launch the app, so start the core survey before checking its queue.
survey state-before-core || die 'Cannot establish pre-contact app-state baseline'
baseline_ready=yes
provider_json queue-initial status
cat "$out/queue-initial.stdout"
confirm idle 'Using the captured status help, confirm this shows zero queued and zero running jobs. An ambiguous response is a stop.'
survey state-after-contact || die 'Cannot recheck core app state after first contact'
record_diff state-contact-diff "$out/state-before-core.stdout" \
    "$out/state-after-contact.stdout" || die 'Outside-container first-contact changes or incomplete diff'

provider_json library library
cat "$out/library.stdout"
printf '%s\n' 'Enter each documented app-state directory as a canonical absolute path, one per line. End with a blank line. Enter no directories only when the response reports none.' >&2
while IFS= read -r path && [ -n "$path" ]; do
    case "$path" in
        /*) ;;
        *) die 'Reported app-state paths must be absolute' ;;
    esac
    case "$path/" in
        *'/../'*|*'/./'*|*'//'*|"$root/"*|"$app/"*|*/Siliconed.app/*)
            die 'Reported app-state path overlaps evidence or bundle, or is noncanonical' ;;
    esac
    case "$root/" in "$path/"*) die 'Reported app-state path includes evidence';; esac
    [ -d "$path" ] || die 'Reported app-state directory is unavailable'
    set -- "$@" "$path"
done
[ "$signal_seen" = no ] || die 'Interrupted before inventory'
printf '%s\n' "$@" > "$out/reported-paths.txt"
confirm reported-paths 'Confirm the list covers the documented app-state directories in the response and is safe for a metadata-only survey.'
survey state-before-reported "$@" || die 'Cannot establish reported-location baseline'
reported_ready=yes

provider_json inventory models
require z-image-inventory jq -es '
    last.models | if type == "array" then map(select(.id == "z-image"))
    else error("missing model inventory") end |
    if length == 1 then .[0] else error("expected one Z-Image model") end
' "$out/inventory.stdout"
capture z-image-license jq -e '.license_accepted == true' "$out/z-image-inventory.stdout" \
    || die 'Z-Image license acceptance is false or unavailable'
capture z-image-installed jq -e '
    (.variant | type == "string" and length > 0) and
    (.variant as $active | any(.variants[]; .variant == $active and .installed == true))
' "$out/z-image-inventory.stdout" || die 'Active Z-Image variant is absent or not installed'
capture z-image-readiness jq -e '.ready == true' "$out/z-image-inventory.stdout" \
    || die 'Z-Image is not ready'
survey state-before-submit-reported "$@" || die 'Cannot recheck reported app state'
record_diff state-preflight-reported-diff "$out/state-before-reported.stdout" \
    "$out/state-before-submit-reported.stdout" || die 'Outside-container preflight changes or incomplete diff'
survey state-before-submit || die 'Cannot recheck core app state'
record_diff state-preflight-diff "$out/state-before-core.stdout" \
    "$out/state-before-submit.stdout" || die 'Outside-container preflight changes or incomplete diff'

host_state() (
    prefix=$1
    capture "$prefix-swap" sysctl vm.swapusage || return 1
    capture "$prefix-memory" memory_pressure || return 1
    # Retain a possibly unavailable pressure level independently of free memory.
    capture "$prefix-pressure-level" sysctl -n kern.memorystatus_vm_pressure_level || :
    capture "$prefix-m7-free" awk '
        /^System-wide memory free percentage: [0-9]+%$/ {
            free=$NF; sub(/%$/, "", free); free+=0; count++
        }
        END {
            if (count != 1 || free > 100) exit 1
            printf "free_percent=%d\nthreshold_percent=55\nmeets_threshold=%s\n",
                free, (free >= 55 ? "true" : "false")
        }
    ' "$out/$prefix-memory.stdout"
)

request_mode=size-seed
if capture identity-changed awk -F '\t' '
    $4 == "differs" { print; changed=1 } END { exit !changed }
' "$out/identity.tsv"; then
    cat "$out/help-add.stdout"
    printf '%s\n' 'Choose based on current add help: size-seed, size, seed, or defaults. Press Ctrl-D to stop if one local Z-Image output is uncertain.' >&2
    IFS= read -r request_mode || die 'No reviewed generation settings'
    case "$request_mode" in size-seed|size|seed|defaults) ;; *) die 'Invalid generation settings choice' ;; esac
fi
printf '%s\n' "$request_mode" > "$out/request-mode.txt"

require images-dir mkdir "$out/images"
cpu_screen busy-before-submit
host_state host-before || die 'Cannot record host admission state'
provider_json queue-final status
require queue-unchanged jq -nes '
    ($initial | length == 1) and ($final | length == 1) and ($initial == $final)
' --slurpfile initial "$out/queue-initial.stdout" --slurpfile final "$out/queue-final.stdout"
[ "$signal_seen" = no ] || die 'Interrupted before submission'

generate() {
    set -- add --wait --out "$out/images" --model z-image --batch 1 \
        'A blue ceramic mug on a wooden table in morning light.'
    case "$request_mode" in size-seed|size) set -- "$@" 512x512 ;; esac
    case "$request_mode" in size-seed|seed) set -- "$@" 42 ;; esac
    capture generation "$helper" "$@"
}
start_generation() {
    generate &
    child=$!
}
generation='submitted, result pending'
start_generation
process_ok=yes
sample=0
while [ ! -f "$out/generation.exit" ]; do
    sample=$((sample + 1))
    census "during-$sample" || process_ok=no
    if ! kill -0 "$child" 2>/dev/null; then
        break
    fi
    capture "during-$sample-delay" sleep 1 || process_ok=no
done
# Catch interruptions without terminating or cancelling a shared-app job.
while kill -0 "$child" 2>/dev/null; do
    wait "$child" || :
done
census after-generation || process_ok=no
host_ok=yes
host_state host-after || host_ok=no
capture after-settle-delay sleep 2 || process_ok=no
census after-settle || process_ok=no
generation='submission attempted'
[ -f "$out/generation.exit" ] && [ "$(cat "$out/generation.exit")" = 0 ] \
    || die 'Generation command failed (inspect its job events and verdict)'
require generation-contract jq -es '
    (last | .ok == true) and
    ([.[] | select(.type == "added")] | length == 1) and
    ([.[] | select(.type == "image")] | length == 1)
' "$out/generation.stdout"
require generation-metadata jq -s '[.[] | select(.type == "added" or .type == "image")]' \
    "$out/generation.stdout"
require image-path jq -ers '
    .[] | select(.type == "image") | .path |
    select(type == "string" and endswith(".png") and (test("[[:cntrl:]]") | not))
' "$out/generation.stdout"
image=$(cat "$out/image-path.stdout")
case "$image" in
    "$out"/images/*) image_leaf=${image#"$out"/images/} ;;
    *) die 'Returned image path is outside the evidence image directory' ;;
esac
case "$image_leaf" in ''|.*|*/*) die 'Unexpected image path' ;; esac
[ ! -L "$out/images" ] && [ -f "$image" ] && [ ! -L "$image" ] \
    || die 'Returned image is unavailable or a symlink'
require image-sha256 shasum -a 256 "$image"
require image-file file -b --mime-type "$image"
[ "$(cat "$out/image-file.stdout")" = image/png ] || die 'Output is not recognized as PNG'
require image-properties sips -g all "$image"
require image-decoded sips -s format png "$image" --out "$out/decoded.png"
require image-size awk '
    $1 == "pixelWidth:" { width=$2 }
    $1 == "pixelHeight:" { height=$2 }
    END { print width "x" height; exit !(width > 0 && height > 0) }
' "$out/image-properties.stdout"
dimensions=$(cat "$out/image-size.stdout")
generation="one PNG exported, hashed and decoded at $dimensions"
case "$request_mode" in
    size-seed|size) [ "$dimensions" = 512x512 ] || die 'Decoded dimensions differ from request' ;;
esac
[ "$host_ok" = yes ] && [ "$process_ok" = yes ] || die 'Post-run host or lifecycle evidence is incomplete'
[ "$signal_seen" = no ] || die 'Interrupted during generation or evidence collection'
result='Probe completed. Reviewer assessment pending.'
