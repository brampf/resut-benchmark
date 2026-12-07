"""Resut Benchmark's offline FLUX.2 Klein entry point and venv inventory."""

import argparse
from contextlib import redirect_stdout
from importlib.metadata import distributions, version
import json
from pathlib import Path
import re
import sys


def inventory():
    packages = {}
    for package in distributions():
        name = re.sub(r"[-_.]+", "-", package.metadata["Name"]).lower()
        if name in packages:
            raise ValueError(f"duplicate installed distribution: {name}")
        packages[name] = package.version
    for name in sorted(packages):
        print(f"{name}=={packages[name]}")


def generate(args):
    import torch
    from diffusers import Flux2KleinPipeline

    if not torch.backends.mps.is_available():
        raise RuntimeError("MPS is unavailable")
    pipeline = Flux2KleinPipeline.from_pretrained(
        args.snapshot, local_files_only=True, torch_dtype=torch.bfloat16
    ).to("mps")
    pipeline.set_progress_bar_config(disable=True)
    images = pipeline(
        prompt=args.prompt,
        width=args.width,
        height=args.height,
        num_inference_steps=args.steps,
        guidance_scale=args.guidance,
        generator=torch.Generator(device="cpu").manual_seed(args.seed),
        num_images_per_prompt=1,
    ).images
    torch.mps.synchronize()
    if len(images) != 1:
        raise ValueError("expected one image")
    images[0].save(args.output, format="PNG")
    return {
        "result_revision": 1,
        "diffusers_version": version("diffusers"),
        "pipeline": type(pipeline).__name__,
        "snapshot_revision": args.snapshot.name,
        "device": str(pipeline.device),
        "prompt": args.prompt,
        "seed": args.seed,
        "width": images[0].width,
        "height": images[0].height,
        "requested_steps": args.steps,
        "guidance_scale": args.guidance,
        "rng": "torch.Generator(cpu)",
        "scheduler": type(pipeline.scheduler).__name__,
        "timesteps": pipeline.scheduler.timesteps.tolist(),
        "sigmas": pipeline.scheduler.sigmas.tolist(),
        "component_dtypes": {
            name: str(getattr(pipeline, name).dtype)
            for name in ("text_encoder", "transformer", "vae")
        },
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    commands.add_parser("inventory")
    generation = commands.add_parser("generate")
    for field in ("snapshot", "output"):
        generation.add_argument(f"--{field}", required=True, type=Path)
    generation.add_argument("--prompt", required=True)
    for field in ("width", "height", "steps", "seed"):
        generation.add_argument(f"--{field}", required=True, type=int)
    generation.add_argument("--guidance", required=True, type=float)
    args = parser.parse_args()
    if args.action == "inventory":
        inventory()
        return
    with redirect_stdout(sys.stderr):
        result = generate(args)
    print(json.dumps(result, allow_nan=False))


if __name__ == "__main__":
    main()
