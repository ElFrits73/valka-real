#!/usr/bin/env bash
# build.sh — compila Valka en modo release
set -euo pipefail

# Verificar Rust
if ! command -v cargo &>/dev/null; then
    echo "Rust no instalado. Instálalo con:"
    echo "  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
    echo "  source ~/.cargo/env"
    exit 1
fi

echo "Rust: $(rustc --version)"
echo "Compilando Valka..."
cargo build --release
echo ""
echo "✓ Compilado en: ./target/release/valka"
echo ""
echo "Prueba rápida:"
echo "  ./target/release/valka help"
