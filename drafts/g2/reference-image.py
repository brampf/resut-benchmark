"""Run one pinned Diffusers workload from a local snapshot without CPU fallback."""

import argparse
import json
from pathlib import Path

import torch
from diffusers import Flux2KleinPipeline, ZImagePipeline


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("model", choices=("klein", "z-image"))
    parser.add_argument("snapshot", type=Path)
    parser.add_argument("prompt")
    parser.add_argument("output", type=Path)
    parser.add_argument("--steps", type=int, required=True)
    parser.add_argument("--size", type=int, required=True)
    parser.add_argument("--seed", type=int, required=True)
    args = parser.parse_args()
    if not torch.backends.mps.is_available():
        raise SystemExit("MPS is unavailable")
    if not (args.snapshot / "model_index.json").is_file():
        raise SystemExit("A provisioned local snapshot is required")

    if args.model == "klein":
        pipeline_type, guidance = Flux2KleinPipeline, 1.0
    else:
        pipeline_type, guidance = ZImagePipeline, 0.0

    pipeline = pipeline_type.from_pretrained(
        args.snapshot, local_files_only=True, torch_dtype=torch.bfloat16
    ).to("mps")
    pipeline.set_progress_bar_config(disable=True)
    generator = torch.Generator(device="cpu").manual_seed(args.seed)
    result = pipeline(
        prompt=args.prompt,
        height=args.size,
        width=args.size,
        num_inference_steps=args.steps,
        guidance_scale=guidance,
        generator=generator,
        num_images_per_prompt=1,
    )
    torch.mps.synchronize()
    result.images[0].save(args.output)
    print(json.dumps({
        "pipeline": pipeline_type.__name__,
        "snapshot_revision": args.snapshot.name,
        "prompt": args.prompt,
        "width": args.size,
        "height": args.size,
        "requested_steps": args.steps,
        "guidance_scale": guidance,
        "rng": "torch.Generator(cpu)",
        "seed": args.seed,
        "device": str(pipeline.device),
        "component_dtypes": {
            name: str(getattr(pipeline, name).dtype)
            for name in ("text_encoder", "transformer", "vae")
        },
        "scheduler": type(pipeline.scheduler).__name__,
        "scheduler_config": dict(pipeline.scheduler.config),
        "timesteps": pipeline.scheduler.timesteps.tolist(),
        "sigmas": pipeline.scheduler.sigmas.tolist(),
    }, sort_keys=True))


if __name__ == "__main__":
    main()
