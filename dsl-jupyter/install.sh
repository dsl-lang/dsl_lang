#!/usr/bin/env bash
# Install the DSL-Lang Jupyter kernel.
# Run this from the project root after building with:
#   cargo build --release -p dsl-jupyter
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BINARY="$REPO_ROOT/target/release/dsl-jupyter"
KERNEL_DIR="$HOME/.local/share/jupyter/kernels/dsl-lang"

if [ ! -f "$BINARY" ]; then
    echo "Error: dsl-jupyter binary not found at $BINARY"
    echo "Build it first: cargo build --release -p dsl-jupyter"
    exit 1
fi

echo "Installing DSL-Lang Jupyter kernel..."

# Create kernel directory
mkdir -p "$KERNEL_DIR"

# Write kernel.json with the absolute path to the binary
cat > "$KERNEL_DIR/kernel.json" <<EOF
{
  "argv": ["$BINARY", "--connection-file", "{connection_file}"],
  "display_name": "DSL-Lang",
  "language": "dsl",
  "interrupt_mode": "signal",
  "metadata": { "debugger": false }
}
EOF

echo "Kernel installed to: $KERNEL_DIR"
echo ""
echo "Available kernels:"
jupyter kernelspec list 2>/dev/null || echo "(jupyter not found in PATH — kernel.json was written anyway)"
echo ""
echo "Start Jupyter with: jupyter notebook"
echo "Select 'DSL-Lang' from the kernel menu."
