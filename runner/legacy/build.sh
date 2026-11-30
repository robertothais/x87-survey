#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
out="$PWD/target/legacy"
mkdir -p "$out"
build_core() {
    RUSTFLAGS='-Cpanic=abort -Crelocation-model=static -Cforce-unwind-tables=no' \
        cargo +nightly-2026-10-24 build --locked --release --example legacy --features legacy \
        -Zjson-target-spec -Zbuild-std=core,alloc -Zbuild-std-features=compiler-builtins-mem --target "$1"
}

case "$1" in
    dos)
        build_core i586-unknown-linux-musl
        ld.lld -m elf_i386 -r --gc-sections -u survey_run -T legacy/dos-sections.ld \
            target/i586-unknown-linux-musl/release/examples/liblegacy.a -o "$out/survey.elf.o"
        python3 legacy/dos-object.py "$out/survey.elf.o" > "$out/dos.s"
        i586-pc-msdosdjgpp-gcc -c "$out/dos.s" -o "$out/dos.o"
        i586-pc-msdosdjgpp-gcc -march=pentium -O2 -s legacy/dos.c "$out/dos.o" -o "$out/dos-stub.exe"
        i586-pc-msdosdjgpp-objcopy -O coff-go32 "$out/dos-stub.exe" "$out/dos.coff"
        cat "${CWSDSTUB:?Set CWSDSTUB to the standalone CWSDPMI loader}" "$out/dos.coff" > "$out/X87DOS.EXE"
        ;;
    windows)
        build_core legacy/i586-windows.json
        cc=i686-w64-mingw32-gcc
        "$cc" -march=pentium -O2 -c legacy/windows.c -o "$out/windows.o"
        host_lib=$(rustc +nightly-2026-10-24 --print target-libdir)
        "$host_lib/../bin/rust-lld" -flavor link /entry:survey_start /machine:x86 /safeseh:no \
            /subsystem:console,4.0 /osversion:4.0 /stack:1048576 /nodefaultlib /opt:ref /timestamp:0 \
            "/out:$out/X87WIN.EXE" "$out/windows.o" target/i586-windows/release/examples/liblegacy.a \
            "$("$cc" -print-file-name=libkernel32.a)" "$("$cc" -print-libgcc-file-name)"
        ;;
    *) exit 2 ;;
esac
