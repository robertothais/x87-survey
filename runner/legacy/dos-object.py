"""Translate the linked ELF sections into input for the DJGPP assembler."""

import sys
from pathlib import Path

from elftools.elf.elffile import ELFFile

path = Path(sys.argv[1]).resolve()
with path.open("rb") as stream:
    elf = ELFFile(stream)
    symbols = elf.get_section_by_name(".symtab")
    names = {".text": "survey_text", ".data": "survey_data", ".bss": "survey_bss"}
    (entry,) = symbols.get_symbol_by_name("survey_run")
    print(".globl _survey_run")
    print(f".set _survey_run, survey_text+{entry['st_value']}")
    for name, label in names.items():
        section = elf.get_section_by_name(name)
        if section is None:
            continue
        print(name)
        print(f".balign {section['sh_addralign']}")
        print(f"{label}:")
        if name == ".bss":
            print(f".space {section['sh_size']}")
            continue

        data = section.data()
        offset = section["sh_offset"]
        pos = 0
        relocs = elf.get_section_by_name(".rel" + name)
        for rel in sorted(
            relocs.iter_relocations() if relocs else (), key=lambda r: r["r_offset"]
        ):
            address = rel["r_offset"]
            if address > pos:
                print(f'.incbin "{path}", {offset + pos}, {address - pos}')
            symbol = symbols.get_symbol(rel["r_info_sym"])
            addend = int.from_bytes(data[address : address + 4], "little", signed=True)
            index = symbol["st_shndx"]
            if index == "SHN_UNDEF":
                target = "_" + symbol.name
            else:
                target = names[elf.get_section(index).name]
                addend += symbol["st_value"]
            # ELF i386 uses inline addends. Let the DOS assembler encode COFF relocations.
            kind = rel["r_info_type"]
            if kind not in (1, 2, 4):
                raise ValueError(f"Unexpected ELF relocation {kind}")
            suffix = "" if kind == 1 else " - ."
            print(f".long {target} + ({addend}){suffix}")
            pos = address + 4
        if pos < len(data):
            print(f'.incbin "{path}", {offset + pos}, {len(data) - pos}')
