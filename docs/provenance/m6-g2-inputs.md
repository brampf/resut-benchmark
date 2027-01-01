# M6 inputs from G2

The implementation used Benchmark-owned black-box observations from G2,
recorded on December 5–6, 2026. The paths in the source column are relative
to `artifacts/g2/`. Fixture products contain synthetic or sanitized data and
are permitted as pure-tier inputs. Original code is MIT. The inventory
records facts about the publisher's Apache-2.0 snapshot. Model weights stay
outside Git. [G2 validation and provenance](https://github.com/brampf/resut-benchmark/blob/0c80d724bef1b6800b785258bf593a5a4b7f84d5/docs/validation/G2-providers.md)

| Input or fixture | G2 source | Source SHA-256 | Checked-in SHA-256 |
| --- | --- | --- | --- |
| [Klein verified inventory](../../schemas/providers/klein-4b-g2-inventory.json) | `klein-verified-files.json` | `c2f8027bfe7c73c281ee5dc85136415861d019c2dc9b6e5af0e41fb466228a84` | Same bytes |
| [MFLUX freeze](../../schemas/providers/mflux-g2.freeze.txt) | `mflux.freeze.txt` | `934f52e461c2f7bb07cac5f9cfd2323c46bc56bc88e71b53beae2d57f0d2fc0c` | Same bytes |
| [Diffusers freeze](../../schemas/providers/diffusers-g2.freeze.txt) | `diffusers.freeze.txt` | `9a574ee31d6700489c435815ce246ec38c929bef7a2afa5df4fc29b12ba88498` | Same bytes |
| [MFLUX metadata fixture](../../tests/fixtures/klein/mflux.metadata.json) | `compare-klein/mflux-trial-1/image.metadata.json` | `ec8df9b5e4eadf1046b6a8f7bb7a093c374c936ba2f18b6166b9b0b55589f4b2` | `5390039047a15b552a4aff7f2441110da53d532681c3ed907c2f7ac3064ba44f` |
| [Diffusers result fixture](../../tests/fixtures/klein/diffusers.result.json) | `compare-klein/diffusers-trial-1/stdout.txt` | `3278d1b37ef419599069aff64ae82fc44106b95a650c6a20c837b8c188de6432` | `08a3c771a3a7015faa310cfd877bb3144ac582b87b7136da6877c97db2a584c7` |
| [PNG fixture](../../tests/fixtures/klein/solid-512.png) | `compare-klein/diffusers-trial-1/image.png` | `8b8d553f357667a7f296cf386fd0ccebedaa170e7a4959073be031a9dd5a8fd4` | `441db58ffce4f5f9c5a57eb3502852be0c10014503b727c7ed5ab111373599ce` |
| Report reference figures | `klein-summary.json` | `7602c302ea68b3216248e7203e6bc27bf281911eb01d9b5d8b95d35ce2d09a0f` | Median, min and max transcribed into the report code |

The MFLUX fixture uses a `SNAPSHOT` placeholder for the local path and omits
the timestamp and provider duration. The Diffusers fixture retains G2's
reported fields used by the adapter, adds the installed version and result
revision, and omits the scheduler configuration dictionary. The 1,497-byte
PNG repeats the first RGB pixel of the G2 Diffusers PNG across a 512 × 512
canvas and carries only IHDR, IDAT and IEND. The pure-tier tests substitute
only their temporary snapshot path for the MFLUX placeholder.
