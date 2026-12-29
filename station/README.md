# Point station: build from source

Test build on RISC Zero 3.2.0. Ready test package for Linux: [0.5.0T](https://github.com/DanilaGrinRus/GSZKR/releases/tag/station-0.5.0T). [What it does and its settings](../docs/STATION.md)

```bash
cargo install --locked risc0-r0vm --version 3.2.0                  # macOS on Apple Silicon: Metal
cargo install --locked risc0-r0vm --version 3.2.0 --features cuda  # Linux with NVIDIA and the CUDA toolkit
station/build.sh kit
station/make-prover.sh kit/provers mine ~/.cargo/bin/r0vm 3.2.0 metal      # or: cuda 8.9
kit/runtime/point-worker --node device try
```

A CUDA prover is built for the generation of the card, `NVCC_APPEND_FLAGS="-arch=sm_89"` for RTX 40. The station needs a first point in `DIR/start`. Take it from the release [`point-4169700`](https://github.com/DanilaGrinRus/GSZKR/releases/tag/point-4169700): unpack `gszkr-4169700-station-start.tar.gz` into `DIR`.
