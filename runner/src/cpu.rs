use alloc::{format, string::String};

#[derive(Default)]
pub struct Cpu {
    pub vendor: String,
    pub family: u32,
    pub model: u32,
    pub stepping: u32,
    pub brand: Option<String>,
    pub microcode: Option<String>,
    pub virtualization: Option<&'static str>,
    // CPUID leaves 1 and 2 as EAX, EBX, ECX and EDX, when the CPU reports them.
    pub processor_info: Option<[u32; 4]>,
    pub cache_descriptors: Option<[u32; 4]>,
    // Shown on screen only; the report keeps the raw CPUID values.
    pub legacy_name: Option<&'static str>,
}

impl Cpu {
    pub fn describe(&self) -> String {
        if self.vendor.is_empty() {
            return "no CPUID instruction".into();
        }
        let name = self.brand.as_deref().or(self.legacy_name);
        let signature = format!(
            "family {} model {} stepping {}",
            self.family, self.model, self.stepping
        );
        match name {
            Some(name) => format!("{name}, {signature}"),
            None => format!("{} {signature}", self.vendor),
        }
    }
}

// Names Linux shows for CPUs without a brand string, from
// arch/x86/kernel/cpu/intel.c and amd.c (legacy_models, and the
// Pentium II/Celeron cache-size names in init_intel), with the Intel names
// the results page uses where they differ (site/names.js and
// site/generations.js).
// `kind` is the processor type from CPUID leaf 1.
fn legacy_name(
    vendor: &str,
    family: u32,
    model: u32,
    stepping: u32,
    kind: u32,
    l2: Option<u32>,
) -> Option<&'static str> {
    if vendor == "AuthenticAMD" {
        return match (family, model) {
            (4, 3) => Some("486 DX/2"),
            (4, 7) => Some("486 DX/2-WB"),
            (4, 8) => Some("486 DX/4"),
            (4, 9) => Some("486 DX/4-WB"),
            (4, 14) => Some("Am5x86-WT"),
            (4, 15) => Some("Am5x86-WB"),
            _ => None,
        };
    }
    if vendor != "GenuineIntel" {
        return None;
    }
    let by_cache = match (family, model, l2) {
        (6, 5, Some(0)) => Some("Celeron (Deschutes)"),
        (6, 5, Some(l2)) if l2 >= 1024 => Some("Pentium II Xeon (Deschutes)"),
        (6, 5, Some(_)) => Some("Pentium II, Pentium II Xeon (Deschutes)"),
        (6, 6, Some(128)) if stepping >= 0xa => Some("Mobile Celeron (Dixon)"),
        (6, 6, Some(128)) => Some("Celeron (Mendocino)"),
        // Intel's Mobile Pentium II datasheet, section 2.4: model 6,
        // stepping 0Ah-0Fh and L2 descriptor 42h. Linux only checks model 5.
        (6, 6, Some(256)) if stepping >= 0xa => Some("Mobile Pentium II (Dixon)"),
        (6, 6, Some(_)) if matches!(stepping, 0 | 5) => Some("Celeron-A"),
        (6, 7, Some(l2)) if l2 >= 1024 => Some("Pentium III Xeon (Katmai)"),
        (6, 7, Some(_)) => Some("Pentium III, Pentium III Xeon (Katmai)"),
        (6, 8, Some(128)) => Some("Celeron (Coppermine)"),
        _ => None,
    };
    by_cache.or(match (family, model) {
        (4, 0) => Some("486 DX-25/33"),
        (4, 1) => Some("486 DX-50"),
        (4, 2) => Some("486 SX"),
        (4, 3) => Some("486 DX/2"),
        (4, 4) => Some("486 SL"),
        (4, 5) => Some("486 SX/2"),
        (4, 7) => Some("486 DX/2-WB"),
        (4, 8) => Some("486 DX/4"),
        (4, 9) => Some("486 DX/4-WB"),
        (5, 0) => Some("Pentium 60/66 A-step"),
        (5, 1) => Some("Pentium 60/66"),
        (5, 2) if matches!(stepping, 0xb | 0xc) => Some("Pentium (P54CS)"),
        (5, 2) => Some("Pentium (P54C)"),
        (5, 3) => Some("OverDrive PODP5V83"),
        (5, 4) => Some("Pentium MMX"),
        (5, 7) => Some("Mobile Pentium 75 - 200"),
        (5, 8) => Some("Mobile Pentium MMX"),
        (5, 9) => Some("Quark SoC X1000"),
        (6, 0) => Some("Pentium Pro A-step"),
        (6, 1) => Some("Pentium Pro"),
        (6, 3) if kind == 1 => Some("Pentium II OverDrive"),
        (6, 3) => Some("Pentium II (Klamath)"),
        (6, 4 | 5) => Some("Pentium II (Deschutes)"),
        (6, 6) => Some("Mobile Pentium II"),
        (6, 7) => Some("Pentium III (Katmai)"),
        (6, 8) => Some("Pentium III (Coppermine)"),
        (6, 10) => Some("Pentium III Xeon (Cascades)"),
        (6, 11) => Some("Pentium III (Tualatin)"),
        (15, 0 | 1) => Some("Pentium 4 (Willamette)"),
        (15, 2) => Some("Pentium 4 (Northwood)"),
        (15, 4) => Some("Pentium 4 (Prescott)"),
        _ => None,
    })
}

// L2 size in KB from CPUID leaf 2 descriptors: 0 when descriptor 0x40 says
// there is none, and None when no descriptor mentions the L2. Sizes follow
// the descriptor table in Linux 6.12 arch/x86/kernel/cpu/cacheinfo.c.
fn l2_from_descriptors(regs: [u32; 4]) -> Option<u32> {
    let mut l2 = None;
    for (i, reg) in regs.into_iter().enumerate() {
        if reg >> 31 != 0 {
            continue;
        }
        // The low byte of EAX is the iteration count, not a descriptor.
        let bytes = reg.to_le_bytes();
        for &descriptor in &bytes[usize::from(i == 0)..] {
            let size = match descriptor {
                0x40 => 0,
                0x39 | 0x3b | 0x41 | 0x79 => 128,
                0x3a => 192,
                0x21 | 0x3c | 0x3f | 0x42 | 0x7a | 0x82 => 256,
                0x3d => 384,
                0x3e | 0x43 | 0x7b | 0x7f | 0x80 | 0x83 | 0x86 => 512,
                0x44 | 0x78 | 0x7c | 0x84 | 0x87 => 1024,
                0x45 | 0x7d | 0x85 => 2048,
                0x48 => 3072,
                0x4e => 6144,
                _ => continue,
            };
            l2 = l2.max(Some(size));
        }
    }
    l2
}

fn signature(eax: u32) -> (u32, u32, u32) {
    let base = (eax >> 8) & 15;
    let family = if base == 15 {
        base + ((eax >> 20) & 255)
    } else {
        base
    };
    let mut model = (eax >> 4) & 15;
    if matches!(base, 6 | 15) {
        model |= ((eax >> 16) & 15) << 4;
    }
    (family, model, eax & 15)
}

// The ID flag in EFLAGS can be toggled only when CPUID exists. Every
// x86-64 processor has CPUID.
#[cfg(target_arch = "x86")]
fn has_cpuid() -> bool {
    let changed: u32;
    unsafe {
        core::arch::asm!(
            "pushfd", "pop {a}", "mov {b}, {a}", "xor {a}, 0x200000",
            "push {a}", "popfd", "pushfd", "pop {a}", "push {b}", "popfd",
            "xor {a}, {b}",
            a = out(reg) changed, b = out(reg) _,
        );
    }
    changed & 0x200000 != 0
}

#[cfg(target_arch = "x86_64")]
fn has_cpuid() -> bool {
    true
}

#[cfg(any(target_arch = "x86_64", target_arch = "x86"))]
pub fn detect() -> Cpu {
    use alloc::{borrow::ToOwned, vec::Vec};
    #[cfg(target_arch = "x86")]
    use core::arch::x86::__cpuid;
    #[cfg(target_arch = "x86_64")]
    use core::arch::x86_64::__cpuid;
    if !has_cpuid() {
        return Cpu::default();
    }
    let info = __cpuid(0);
    let vendor = [info.ebx, info.edx, info.ecx]
        .map(u32::to_le_bytes)
        .concat();
    let vendor = String::from_utf8_lossy(&vendor).into_owned();
    let sig = (info.eax >= 1).then(|| __cpuid(1));
    let (family, model, stepping) = sig.map_or((0, 0, 0), |r| signature(r.eax));
    // CPUs without extended leaves may return unrelated basic-leaf data here.
    let extended = __cpuid(0x80000000).eax;
    let brand = (extended & 0xffff_0000 == 0x8000_0000 && extended >= 0x8000_0004)
        .then(|| {
            let mut bytes = Vec::with_capacity(48);
            for leaf in 0x80000002..=0x80000004 {
                let r = __cpuid(leaf);
                for word in [r.eax, r.ebx, r.ecx, r.edx] {
                    bytes.extend(word.to_le_bytes());
                }
            }
            String::from_utf8_lossy(&bytes)
                .trim_matches('\0')
                .trim()
                .to_owned()
        })
        .filter(|b| !b.is_empty());
    let cache_descriptors = (info.eax >= 2).then(|| {
        let r = __cpuid(2);
        [r.eax, r.ebx, r.ecx, r.edx]
    });
    let l2 = cache_descriptors.and_then(l2_from_descriptors);
    let virtualization = sig
        .is_some_and(|r| r.ecx >> 31 != 0)
        .then_some("hypervisor detected");
    Cpu {
        legacy_name: legacy_name(
            &vendor,
            family,
            model,
            stepping,
            sig.map_or(0, |r| (r.eax >> 12) & 3),
            l2,
        ),
        vendor,
        family,
        model,
        stepping,
        brand,
        microcode: None,
        virtualization,
        processor_info: sig.map(|r| [r.eax, r.ebx, r.ecx, r.edx]),
        cache_descriptors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decodes_pentium_core_and_extended_family() {
        assert_eq!(signature(0x0524), (5, 2, 4));
        assert_eq!(signature(0x406e3), (6, 78, 3));
        assert_eq!(signature(0x10f82), (15, 24, 2));
        assert_eq!(signature(0x00200f10), (17, 1, 0));
    }

    #[test]
    fn names_cpus_without_a_brand_string() {
        let intel = "GenuineIntel";
        assert_eq!(legacy_name(intel, 5, 2, 6, 0, None), Some("Pentium (P54C)"));
        assert_eq!(
            legacy_name(intel, 5, 2, 0xc, 0, None),
            Some("Pentium (P54CS)")
        );
        // The Mendocino Celeron and the Mobile Pentium II share family 6 model 6.
        assert_eq!(
            legacy_name(intel, 6, 6, 5, 0, Some(128)),
            Some("Celeron (Mendocino)")
        );
        assert_eq!(
            legacy_name(intel, 6, 6, 10, 0, Some(256)),
            Some("Mobile Pentium II (Dixon)")
        );
        // Below stepping 0Ah it is a Celeron, whatever the cache says.
        assert_eq!(legacy_name(intel, 6, 6, 5, 0, Some(256)), Some("Celeron-A"));
        assert_eq!(
            legacy_name(intel, 6, 6, 10, 0, Some(512)),
            Some("Mobile Pentium II")
        );
        assert_eq!(
            legacy_name(intel, 6, 5, 2, 0, Some(0)),
            Some("Celeron (Deschutes)")
        );
        // A 512 KB L2 does not tell a Pentium II from a Pentium II Xeon.
        assert_eq!(
            legacy_name(intel, 6, 5, 2, 0, Some(512)),
            Some("Pentium II, Pentium II Xeon (Deschutes)")
        );
        assert_eq!(
            legacy_name(intel, 6, 5, 2, 0, Some(1024)),
            Some("Pentium II Xeon (Deschutes)")
        );
        assert_eq!(
            legacy_name(intel, 6, 6, 10, 0, Some(128)),
            Some("Mobile Celeron (Dixon)")
        );
        assert_eq!(
            legacy_name(intel, 6, 7, 3, 0, Some(512)),
            Some("Pentium III, Pentium III Xeon (Katmai)")
        );
        assert_eq!(
            legacy_name(intel, 6, 7, 3, 0, Some(2048)),
            Some("Pentium III Xeon (Katmai)")
        );
        assert_eq!(
            legacy_name(intel, 6, 10, 1, 0, Some(1024)),
            Some("Pentium III Xeon (Cascades)")
        );
        assert_eq!(
            legacy_name(intel, 6, 3, 4, 0, Some(512)),
            Some("Pentium II (Klamath)")
        );
        assert_eq!(
            legacy_name(intel, 6, 3, 2, 1, Some(512)),
            Some("Pentium II OverDrive")
        );
        assert_eq!(
            legacy_name(intel, 15, 0, 7, 0, None),
            Some("Pentium 4 (Willamette)")
        );
        assert_eq!(
            legacy_name(intel, 15, 4, 1, 0, None),
            Some("Pentium 4 (Prescott)")
        );
        assert_eq!(legacy_name(intel, 15, 5, 0, 0, None), None);
        assert_eq!(
            legacy_name("AuthenticAMD", 4, 15, 4, 0, None),
            Some("Am5x86-WB")
        );
        assert_eq!(legacy_name("AuthenticAMD", 5, 2, 0, 0, None), None);
        assert_eq!(legacy_name("CyrixInstead", 5, 2, 0, 0, None), None);
    }

    #[test]
    fn reads_l2_size_from_cache_descriptors() {
        // A Mendocino Celeron reports 0x41 for its 128 KB L2.
        assert_eq!(
            l2_from_descriptors([0x0302_0101, 0, 0, 0x0841_0408]),
            Some(128)
        );
        // 0x40 says there is no L2; with no L2 descriptor at all, the size is unknown.
        assert_eq!(
            l2_from_descriptors([0x0302_0101, 0, 0, 0x0840_0408]),
            Some(0)
        );
        assert_eq!(l2_from_descriptors([0x0302_0101, 0, 0, 0x0408]), None);
        // Registers with bit 31 set hold no descriptors.
        assert_eq!(l2_from_descriptors([0x0302_0101, 0, 0, 0x8843_0408]), None);
        // The count byte in EAX is not a descriptor, even when it equals one.
        assert_eq!(l2_from_descriptors([0x0302_0141, 0, 0, 0]), None);
    }

    #[test]
    fn describes_named_unnamed_and_cpuid_less_cpus() {
        let mut cpu = Cpu {
            vendor: "GenuineIntel".into(),
            family: 6,
            model: 6,
            stepping: 5,
            legacy_name: Some("Celeron (Mendocino)"),
            ..Cpu::default()
        };
        assert_eq!(
            cpu.describe(),
            "Celeron (Mendocino), family 6 model 6 stepping 5"
        );
        cpu.brand = Some("Intel(R) N100".into());
        assert_eq!(cpu.describe(), "Intel(R) N100, family 6 model 6 stepping 5");
        cpu.brand = None;
        cpu.legacy_name = None;
        assert_eq!(cpu.describe(), "GenuineIntel family 6 model 6 stepping 5");
        assert_eq!(Cpu::default().describe(), "no CPUID instruction");
    }
}
