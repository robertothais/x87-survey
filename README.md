# x87-survey

For downloads and submissions, see [x87survey.org](https://x87survey.org/).

## Build for your machine

On x86-64 Linux or Windows, use a recent stable Rust toolchain. On Windows,
you also need the Visual Studio C++ build tools and a Windows SDK. Run this
command from the repository root.

```sh
cargo build --release --locked --manifest-path runner/Cargo.toml
```

Cargo writes the executable to `runner/target/release/x87-survey` on Linux
and `runner/target/release/x87-survey.exe` on Windows.

## Build for DOS or older Windows

On x86-64 Linux, install the nightly toolchain and Rust sources.

```sh
rustup toolchain install nightly-2026-10-24 --profile minimal --component rust-src
```

### Older Windows

Install the 32-bit MinGW-w64 compiler, available as `gcc-mingw-w64-i686` on
Ubuntu. Run `runner/legacy/build.sh windows` to produce
`runner/target/legacy/X87WIN.EXE`.

### DOS

Put the DJGPP cross tools, `ld.lld`, and a `python3` with `pyelftools` 0.32 on
`PATH`. Extract `bin/CWSDSTUB.EXE` from the CWSDPMI archive.
[DJGPP GCC 12.2.0](https://github.com/andrewwutw/build-djgpp/releases/tag/v3.4) ·
[CWSDPMI release 7](https://www.delorie.com/pub/djgpp/current/v2misc/csdpmi7b.zip)

```sh
CWSDSTUB=/absolute/path/to/CWSDSTUB.EXE runner/legacy/build.sh dos
```

The script writes `runner/target/legacy/X87DOS.EXE`.
