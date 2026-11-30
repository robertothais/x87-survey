#[cfg(target_os = "linux")]
fn microcode(_vendor: &[u8]) -> Option<String> {
    let text = std::fs::read_to_string("/proc/cpuinfo").ok()?;
    let mut revisions = text.lines().filter_map(|line| {
        let (k, v) = line.split_once(':')?;
        (k.trim() == "microcode").then(|| v.trim())
    });
    let first = revisions.next()?;
    (!first.is_empty() && revisions.all(|r| r == first)).then(|| first.to_owned())
}

#[cfg(target_os = "macos")]
fn sysctl(name: &str) -> Option<String> {
    let command = std::process::Command::new("/usr/sbin/sysctl")
        .args(["-n", name])
        .output()
        .ok()?;
    if !command.status.success() {
        return None;
    }
    Some(String::from_utf8(command.stdout).ok()?.trim().to_owned())
}

#[cfg(target_os = "macos")]
fn microcode(_vendor: &[u8]) -> Option<String> {
    sysctl("machdep.cpu.microcode_version")
}

#[cfg(target_os = "windows")]
fn microcode(vendor: &[u8]) -> Option<String> {
    if vendor != b"GenuineIntel" {
        return None;
    }
    // The Intel Update Revision registry value contains IA32_BIOS_SIGN_ID.
    let output = std::process::Command::new("reg.exe")
        .args([
            "query",
            r"HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0",
            "/v",
            "Update Revision",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let hex = text.split_once("REG_BINARY")?.1.trim();
    if hex.len() != 16 || !hex.is_ascii() {
        return None;
    }
    let bits = u64::from_str_radix(hex, 16).ok()?.swap_bytes();
    Some(format!("0x{:x}", bits >> 32))
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
fn microcode(_vendor: &[u8]) -> Option<String> {
    None
}

#[cfg(any(target_arch = "x86_64", target_arch = "x86"))]
pub fn detect() -> crate::cpu::Cpu {
    let mut cpu = crate::cpu::detect();
    cpu.microcode = microcode(cpu.vendor.as_bytes());
    #[cfg(target_os = "macos")]
    {
        cpu.virtualization = if sysctl("sysctl.proc_translated").as_deref() == Some("1") {
            Some("translated")
        } else {
            cpu.virtualization
        };
    }
    #[cfg(target_os = "linux")]
    {
        // Some x86 translators synthesize /proc/cpuinfo. The MIDR register is
        // exposed by the running Arm kernel.
        cpu.virtualization =
            if std::path::Path::new("/sys/devices/system/cpu/cpu0/regs/identification/midr_el1")
                .exists()
            {
                Some("translated")
            } else {
                cpu.virtualization
            };
    }
    cpu
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;
    #[test]
    fn amd_skips_intel_update_revision() {
        assert_eq!(microcode(b"AuthenticAMD"), None);
    }
}
