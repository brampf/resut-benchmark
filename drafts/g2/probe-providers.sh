#!/bin/bash
set -u

if [[ $# != 2 ]]; then
    echo "Usage: $0 NEW_EVIDENCE_DIRECTORY PROJECT_VENVS_DIRECTORY" >&2
    exit 2
fi
evidence=$1
venvs=$2
mkdir "$evidence" || exit 1

export HF_HUB_OFFLINE=1 HF_HUB_DISABLE_TELEMETRY=1
export TRANSFORMERS_OFFLINE=1 PYTHONDONTWRITEBYTECODE=1
ulimit -c 0

capture() {
    local name=$1
    shift
    "$@" >"$evidence/$name.stdout" 2>"$evidence/$name.stderr"
    printf '%s\t%s\n' "$name" "$?" >>"$evidence/exit-codes.tsv"
}

identity() {
    local plist="$1/Contents/Info.plist"
    local bin
    /usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' "$plist" &&
        /usr/libexec/PlistBuddy -c 'Print CFBundleVersion' "$plist" &&
        bin=$(/usr/libexec/PlistBuddy -c 'Print CFBundleExecutable' "$plist") &&
        file "$1/Contents/MacOS/$bin" &&
        shasum -a 256 "$1/Contents/MacOS/$bin"
}

siliconed=/Applications/Siliconed.app
helper="$siliconed/Contents/Helpers/silicontrol"
capture siliconed identity "$siliconed"
capture siliconed-helper shasum -a 256 "$helper"
capture siliconed-help "$helper" --help
capture siliconed-models-help "$helper" help models
capture siliconed-add-help "$helper" help add
capture siliconed-contract-help "$helper" help contract
capture draw-things identity '/Applications/Draw Things.app'

for entry in mflux-generate-flux2 mflux-generate-z-image-turbo; do
    capture "$entry-digest" shasum -a 256 "$venvs/mflux/bin/$entry"
    capture "$entry-help" "$venvs/mflux/bin/$entry" --help
done
capture mlx-metal "$venvs/mflux/bin/python" -c '
import mlx.core as mx
print("MLX Metal available:", mx.metal.is_available())
'
capture mflux-versions "$venvs/mflux/bin/python" -c '
from importlib.metadata import version
for package in ("mflux", "mlx", "mlx-metal", "huggingface-hub"):
    print(package, version(package))
'
capture reference-python-digest shasum -a 256 "$venvs/diffusers/bin/python"
capture hf-digest shasum -a 256 "$venvs/diffusers/bin/hf"
capture hf-version "$venvs/diffusers/bin/hf" --version
capture torch-mps "$venvs/diffusers/bin/python" -c '
import torch
print("Torch:", torch.__version__)
print("MPS built:", torch.backends.mps.is_built())
print("MPS available:", torch.backends.mps.is_available())
'
capture diffusers-api "$venvs/diffusers/bin/python" -c '
import inspect
from importlib.metadata import version
from diffusers import Flux2KleinPipeline, ZImagePipeline

for package in ("diffusers", "transformers", "accelerate", "huggingface-hub", "pillow"):
    print(package, version(package))
for pipeline in (Flux2KleinPipeline, ZImagePipeline):
    print(pipeline.__name__, inspect.signature(pipeline.__call__))
'
