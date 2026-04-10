# Valka Core — Motor de Documentos
## Holskyn Lab | v0.1.0

Motor de documentos 100% en Rust. Cero dependencias externas.
Todo el código es original: parsers, compresión, búsqueda, todo.

## Compilar

```bash
# 1. Instalar Rust (una sola vez)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source ~/.cargo/env

# 2. Compilar en modo release
cargo build --release

# El binario queda en:
./target/release/valka
```

## Uso

```bash
valka help
valka info     documento.pdf
valka text     documento.pdf
valka text     documento.pdf -p 3        # página específica
valka search   documento.pdf "consulta"
valka pages    documento.pdf
valka check    documento.pdf
valka convert  documento.pdf -o salida.txt
valka bench    documento.pdf
```

## Formatos soportados

| Formato | Leer | Metadatos | Texto | Búsqueda |
|---------|------|-----------|-------|----------|
| PDF     | ✓    | ✓         | ✓     | ✓        |
| DOCX    | ✓    | ✓         | ✓     | ✓        |
| ODT     | ✓    | ✓         | ✓     | ✓        |
| JPEG    | ✓    | ✓         | —     | —        |
| PNG     | ✓    | ✓         | —     | —        |
| WebP    | ✓    | ✓         | —     | —        |
| GIF     | ✓    | ✓         | —     | —        |
| BMP     | ✓    | ✓         | —     | —        |
| TIFF    | ✓    | ✓         | —     | —        |
| TXT/MD  | ✓    | —         | ✓     | ✓        |

## Arquitectura

```
valka-core/
├── crates/
│   ├── valka-alloc      Arena allocator — zero-cost memory
│   ├── valka-io         MmapFile + BufReader binario
│   ├── valka-compress   Deflate/Inflate · LZW · RLE · CRC32 · Adler32
│   ├── valka-pdf        PDF ISO 32000-2 — lexer, parser, xref, extracción
│   ├── valka-docx       DOCX/ODT — ZIP + XML + parser propios
│   ├── valka-image      JPEG/PNG/WebP/GIF/BMP/TIFF — info y detección
│   ├── valka-search     Boyer-Moore-Horspool — búsqueda full-text
│   ├── valka-document   Sesión unificada, anotaciones, undo/redo
│   └── valka-cli        CLI — 8 comandos completos
```

## Tests

```bash
cargo test --workspace
```

---
*Holskyn Lab — Código 100% original, cero dependencias externas.*
