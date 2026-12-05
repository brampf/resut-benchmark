#!/bin/bash
set -u

if [[ $# != 2 ]]; then
    echo "Usage: $0 NEW_EVIDENCE_DIRECTORY SCRATCH_DIRECTORY" >&2
    exit 2
fi
evidence=$1
scratch=$2
mkdir -p "$scratch" && mkdir "$evidence" || exit 1

capture() {
    local name=$1
    shift
    "$@" >"$evidence/$name.stdout" 2>"$evidence/$name.stderr"
    printf '%s\t%s\n' "$name" "$?" >>"$evidence/exit-codes.tsv"
}

hardware() {
    set -o pipefail
    system_profiler SPHardwareDataType SPDisplaysDataType |
        sed -E '/Serial Number|UUID|UDID/d'
}

competitors() {
    local processes
    processes=$(ps -axo comm) || return "$?"
    printf '%s\n' "$processes" |
        grep -Ei 'siliconed|drawthings|mflux|diffusers|ollama|lm studio|llama|mlx'
}

capture macos sw_vers
capture architecture uname -m
capture hardware hardware
capture disk df -h .
capture memory-pressure memory_pressure -Q
capture swap sysctl vm.swapusage
capture thermal pmset -g therm
capture competitors competitors
capture metal swift -module-cache-path "$scratch" -e '
import Metal
import Darwin

guard let device = MTLCreateSystemDefaultDevice() else {
    print("No Metal device visible")
    exit(1)
}
print(device.name)
'
