# Improvements by Engine version

This table covers complete Benchmark runs, so far up to Engine 0.5.0. Measurements of 0.7.0 are on the
[Engine's performance page](https://github.com/brampf/resut-engine/blob/main/docs/performance.md).

Reference hardware is Apple M5 Pro with 64 GB, running macOS 27.3.1.

Use only measured Benchmark run data and add one row per comparison.
Give each side's timing median, range and sample count for both job phases.
A person or the milestone reviewer must inspect the images before recording
the image result. Leave out runs that overlapped other heavy work.

Times are seconds per image, shown as median (minimum–maximum, n).
The first job follows an Engine start. For FLUX.2 Klein and Z-Image it
includes loading the model, and follow-up jobs use the loaded model.
FLUX 3 reads its weights for every job. The MLX peak covers follow-up jobs
in decimal GB.

| Model | Size | Steps | Engine | First job | Follow-up job | MLX peak | Images | Date | Benchmark run ID |
| --- | --- | ---: | --- | --- | --- | --- | --- | --- | --- |
| FLUX 3 Image Klein | 1024 × 1024 | 16 | 0.4.0 → 0.5.0 | 130.7 (130.4–131.1, 2) → 59.2 (58.1–60.3, 2), 55% less | 131.1 (130.5–131.3, 4) → 58.2 (57.3–60.1, 4), 56% less | 20.70 → 20.78 | Different files, no visible difference | 2026-12-30 | `c7e882627be4a5c5860e6811e3206b0b` |
| FLUX.2 Klein | 512 × 512 | 4 | 0.4.0 → 0.5.0 | 5.64 (5.63–5.65, 2) → 5.22 (5.21–5.24, 2), 7% less | 2.99 (2.94–3.12, 10) → 2.73 (2.67–2.84, 10), 9% less | 15.91 → 15.91 | Identical files | 2026-12-30 | `adc070bf3e18ab4f5e931e31b5a4fa9d` |
| Z-Image-Turbo | 512 × 512 | 9 | 0.4.0 → 0.5.0 | 11.13 (11.03–11.24, 2) → 10.52 (10.39–10.65, 2), 6% less | 7.22 (7.03–7.46, 10) → 6.85 (6.75–7.00, 10), 5% less | 22.08 → 22.08 | Identical files | 2026-12-30 | `d4f110142e4797640758976170835933` |

Each comparison uses one prompt and one seed. The image result applies to
that prompt, seed and size.

Engine 0.5.0 reports `accelerated_fp32_products` for FLUX 3, and 0.4.0
reports no optimization. Each version repeated its own file exactly.
Between the versions, the largest channel difference is 10 of 255, the
mean is 0.24 and the PSNR is 54.2 dB. The reviewer compared both images
side by side and enlarged the area with the largest difference.
