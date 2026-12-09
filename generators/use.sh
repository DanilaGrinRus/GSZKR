# Choose the prover for this shell. Source it, do not run it:
#
#   source generators/use.sh             the NVIDIA build if it is here and a card answers, else the processor
#   source generators/use.sh cuda
#   source generators/use.sh cpu
#   source generators/use.sh zluda <folder with ZLUDA's libraries>     AMD Radeon: an experiment, see the README
#
# Sets RISC0_SERVER_PATH (the r0vm every tool here calls) and BUNDLE (for the header tools).
_g_here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
_g_root="$(dirname "$_g_here")"
_g_cuda="$_g_root/M3-prover/from-scratch/cuda/build/cuda/tools/bin/r0vm"
_g_cpu="$_g_here/build/cpu/bin/r0vm"
_g_variant="${1:-auto}"
if [ "$_g_variant" = auto ]; then
    if [ -x "$_g_cuda" ] && command -v nvidia-smi >/dev/null 2>&1 && nvidia-smi >/dev/null 2>&1; then _g_variant=cuda; else _g_variant=cpu; fi
fi
unset RISC0_DEV_MODE
case "$_g_variant" in
    cuda|zluda)
        export RISC0_SERVER_PATH="$_g_cuda" BUNDLE="$_g_here/build/bundle-cuda"
        if [ "$_g_variant" = zluda ]; then
            if [ -d "${2:-}" ]; then export LD_LIBRARY_PATH="$(cd "$2" && pwd)${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
            else echo "use.sh zluda <folder with ZLUDA's libcuda.so>"; fi
        elif [ -d /usr/lib/wsl/lib ]; then
            case ":${LD_LIBRARY_PATH:-}:" in *:/usr/lib/wsl/lib:*) ;; *) export LD_LIBRARY_PATH="/usr/lib/wsl/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" ;; esac
        fi ;;
    cpu)
        export RISC0_SERVER_PATH="$_g_cpu" BUNDLE="$_g_here/build/bundle-cpu" ;;
    *)  echo "use.sh: cuda, cpu or zluda <folder>" ;;
esac
if [ -x "${RISC0_SERVER_PATH:-}" ]; then echo "prover: $_g_variant  ($RISC0_SERVER_PATH)"
else echo "no r0vm at ${RISC0_SERVER_PATH:-?}: run generators/setup.sh ${_g_variant/zluda/cuda} first"; fi
unset _g_here _g_root _g_cuda _g_cpu _g_variant
