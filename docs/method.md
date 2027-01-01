# How a fair comparison works

[Documentation](README.md) · [Build and run](running.md) · [Exact rules](host-policy.md)

You do not need statistics for this page. It explains the traps in measuring image
generators on a Mac, and what Resut Benchmark does about each.

## Trap 1: the first picture is different

Before it can draw, a program must start and load several gigabytes of model. Some programs do
that for every picture, others once.

**What we do:** each picture belongs to a phase, and phases are never mixed.

| Phase | Meaning |
|---|---|
| `process_cold` | Starting the background service |
| `model_cold` | First picture, including loading the model |
| `warm` | Further pictures with the model ready |
| `per_invocation` | Programs that start anew for each picture |

A *block* is one turn of one program. It normally starts with a warm-up picture that does not count, followed by five that
do. For the Engine, starting the service and the first picture come before that and are measured separately. Qwen
Turbo and FLUX 3 have no warm-up, because the Engine reads these large models anew for every picture.

## Trap 2: the Mac changes while you measure

It gets warm, files move into memory, a backup starts. If you run all of A and then all of B, you
measure the Mac and not the program.

**What we do:** the programs take turns in a fixed order, such as A, B, B, A. With three programs,
each one goes first, second and third once.

## Trap 3: something else is running

**What we do:** before and after each block we check free memory, memory pressure, swapping, heat and
known competitors. During each picture we record how busy the processor was with other things. The supplied Engine
comparisons set a limit for this. Pictures above it stay in the record, but do not count. Your own GPU jobs wait for each
other if they use the same lock file.

If the check *after* a block fails, no further block starts, and the finished one does not count either. Its pictures and
times stay in the record, and the report says why they were left out. If too little is left for a fair comparison, the verdict is
`inconclusive`.

## Trap 4: comparing apples with oranges

**What we do:** the same model files, checked by checksum, the same size, precision and prompt.
Program versions are pinned. Some things cannot be made equal:

- The number of steps is normally the same. Z-Image is the exception: MFLUX is set to eight steps, the Engine to nine.
- Programs turn a seed into noise differently, so they draw different pictures.
- macOS counts model files in memory differently depending on how a program reads them. We do not compare such values.

## Trap 5: seeing what you hope to see

Small differences are often just noise. And if you choose the limits after seeing the numbers,
you will find a limit that fits.

**What we do:** for a verdict, the limits are fixed and sealed with a checksum before the run.
We compare medians, and calculate how much the difference could vary by chance. If a clear statement is
not possible, the verdict is `inconclusive`.

| Verdict | In plain words |
|---|---|
| `improved` | Clearly faster: even the cautious estimate is better than the limit. With a limit of 5%, that is more than 5% faster |
| `within_budget` | No relevant slowdown |
| `regressed` | Slower than allowed |
| `inconclusive` | The data does not say |

How small a difference can we trust? To find out, we ran a version against itself. With FLUX.2 klein, the two
"different" versions were about 2% apart. That is why the limit there is 5%.

## Trap 6: fast and wrong

**What we do:** every report shows the pictures side by side. A person looks at them before we record a
speed-up in the [results](improvements.md). Whether the calculation inside is accurate is checked separately
by the Engine project. [How](https://github.com/brampf/resut-engine/blob/main/docs/accuracy.md)

## What we cannot do

- macOS does not tell us which program uses the GPU. We use processor activity as a substitute.
- Results come from one Mac and a few prompts. They show a direction and are not valid for every machine.
- We do not rate the beauty of a picture.
- Benchmark and Engine have the same author. Everything needed to check our work is public.
