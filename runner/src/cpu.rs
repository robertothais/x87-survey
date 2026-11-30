use alloc::string::String;

#[derive(Default)]
pub struct Cpu {
    pub vendor: String,
    pub family: u32,
    pub model: u32,
    pub stepping: u32,
    pub brand: Option<String>,
    pub microcode: Option<String>,
    pub virtualization: Option<&'static str>,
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

#[cfg(any(target_arch = "x86_64", target_arch = "x86"))]
pub fn detect() -> Cpu {
    use alloc::{borrow::ToOwned, vec::Vec};
    #[cfg(target_arch = "x86")]
    use core::arch::x86::__cpuid;
    #[cfg(target_arch = "x86_64")]
    use core::arch::x86_64::__cpuid;
    let info = __cpuid(0);
    let vendor = [info.ebx, info.edx, info.ecx]
        .map(u32::to_le_bytes)
        .concat();
    let sig = __cpuid(1);
    let (family, model, stepping) = signature(sig.eax);
    let brand = (__cpuid(0x80000000).eax >= 0x80000004)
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
    let virtualization = (sig.ecx >> 31 != 0).then_some("hypervisor detected");
    Cpu {
        vendor: String::from_utf8_lossy(&vendor).into_owned(),
        family,
        model,
        stepping,
        brand,
        microcode: None,
        virtualization,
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
}
