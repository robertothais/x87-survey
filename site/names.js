// Processor names and cores from a report's CPUID fields.
import { cores } from "./cores.js";

// Names for processors without a brand string. Models shared by several
// product lines are left out; the brand index or cache size names those.
const legacyNames = {
  GenuineIntel: {
    "5/0": "Pentium",
    "5/1": "Pentium",
    "5/2": "Pentium",
    "5/3": "Pentium OverDrive",
    "5/4": "Pentium MMX",
    "5/7": "Mobile Pentium",
    "5/8": "Mobile Pentium MMX",
    "6/1": "Pentium Pro",
    "6/3": "Pentium II",
    "6/7": "Pentium III",
    "6/10": "Pentium III Xeon",
  },
  AuthenticAMD: {
    "4/3": "Am486",
    "4/7": "Am486",
    "4/8": "Am486",
    "4/9": "Am486",
    "4/14": "Am5x86",
    "4/15": "Am5x86",
  },
};

// Brand index values from CPUID leaf 1, EBX bits 7-0, defined from the
// Pentium III, model 8 (Intel AP-485, Table 9).
const brandIndexes = {
  1: "Celeron",
  2: "Pentium III",
  3: "Pentium III Xeon",
  4: "Pentium III",
  6: "Mobile Pentium III-M",
  7: "Mobile Celeron",
};

// L2 sizes in KB of the CPUID leaf 2 descriptors, as in runner/src/cpu.rs.
const l2Sizes = {
  0x40: 0,
  0x39: 128,
  0x3b: 128,
  0x41: 128,
  0x79: 128,
  0x3a: 192,
  0x21: 256,
  0x3c: 256,
  0x3f: 256,
  0x42: 256,
  0x7a: 256,
  0x82: 256,
  0x3d: 384,
  0x3e: 512,
  0x43: 512,
  0x7b: 512,
  0x7f: 512,
  0x80: 512,
  0x83: 512,
  0x86: 512,
  0x44: 1024,
  0x78: 1024,
  0x7c: 1024,
  0x84: 1024,
  0x87: 1024,
  0x45: 2048,
  0x7d: 2048,
  0x85: 2048,
  0x48: 3072,
  0x4e: 6144,
};

// The L2 size from CPUID leaf 2, or undefined when no descriptor gives one.
function l2Size(descriptors) {
  let l2;
  descriptors.forEach((hex, i) => {
    const register = parseInt(hex, 16);
    if (register >>> 31) return;
    // The low byte of EAX is the iteration count, not a descriptor.
    for (let byte = i === 0 ? 1 : 0; byte < 4; byte++) {
      const size = l2Sizes[(register >>> (8 * byte)) & 0xff];
      if (size !== undefined) l2 = Math.max(l2 ?? 0, size);
    }
  });
  return l2;
}

// Names an Intel processor without a brand string from the brand index, then
// the L2 size, then family and model, following Intel AP-485, section 3.2.
function intelName({
  family,
  model,
  stepping,
  processor_info,
  cache_descriptors,
}) {
  if (family === 4) return "486";
  // Steppings 0 and 5 of model 6 are Mendocino Celerons.
  if (family === 6 && model === 6 && (stepping === 0 || stepping === 5))
    return "Celeron";
  if (processor_info && family === 6 && model >= 8) {
    const index = parseInt(processor_info[1], 16) & 0xff;
    if (index === 3 && model === 11 && stepping === 1) return "Celeron";
    if (brandIndexes[index]) return brandIndexes[index];
  }
  const l2 = cache_descriptors ? l2Size(cache_descriptors) : undefined;
  if (l2 !== undefined && family === 6) {
    if (model === 5 && l2 === 0) return "Celeron";
    if (model === 5 && l2 >= 1024) return "Pentium II Xeon";
    if (model === 5) return "Pentium II";
    if (model === 6 && l2 === 128) return "Celeron";
    if (model === 6 && l2 === 256) return "Mobile Pentium II";
    if (model === 7 && l2 >= 1024) return "Pentium III Xeon";
    if (model === 8 && l2 === 128) return "Celeron";
    if (model === 8 && l2 >= 256) return "Pentium III";
  }
  return legacyNames.GenuineIntel[`${family}/${model}`];
}

const vendors = {
  GenuineIntel: "Intel",
  AuthenticAMD: "AMD",
  CyrixInstead: "Cyrix",
  CentaurHauls: "Centaur",
  RiseRiseRise: "Rise",
};

// Brand strings the rules below would mangle, in lowercase. The AMD names
// follow AMD publication 20734, Table 6.
const brandNames = {
  "amd-k6tm w/ multimedia extensions": "AMD-K6",
  "amd-k6(tm) w/ multimedia extensions": "AMD-K6",
  "amd-k6(tm) 3d processor": "AMD-K6-2",
  "amd-k6(tm) 3d+ processor": "AMD-K6-III",
  "amd-k7(tm) processor": "AMD Athlon",
  "cyrix mediagxtm mmxtm enhanced": "Cyrix MediaGX MMX Enhanced",
  "geode(tm) integrated processor by national semi":
    "Geode Integrated Processor by National Semi",
  "geode(tm) integrated processor by amd pcs":
    "Geode Integrated Processor by AMD PCS",
};

// Shortens a brand string to the product name: drops trademark marks, the
// word CPU, the clock speed, and phrases such as "6-Core Processor".
function brandName(brand) {
  const known = brandNames[brand.trim().toLowerCase()];
  if (known) return known;
  return (
    brand
      .replace(/\((R|TM)\)/gi, "")
      // Clock speeds: everything from "@", "(… GHz …)", or a bare "2.80GHz".
      .replace(/@.*$|\([^)]*[GM]Hz[^)]*\)|[\d.]+\s*[GM]Hz/gi, "")
      .replace(/\bCPU\b/g, "")
      .replace(/\s(\d+-Core|Dual[- ]Core|Quad[- ]Core)?\s*Processor\b/gi, "")
      .replace(/\s+/g, " ")
      .trim()
  );
}

export function cpuName(cpu) {
  if (cpu.brand) return brandName(cpu.brand);
  if (!cpu.vendor) return "CPUID unavailable";
  const vendor = vendors[cpu.vendor] ?? cpu.vendor;
  const name =
    cpu.vendor === "GenuineIntel"
      ? intelName(cpu)
      : legacyNames[cpu.vendor]?.[`${cpu.family}/${cpu.model}`];
  return name ? `${vendor} ${name}` : vendor;
}

// The core and the year its model first shipped. Intel 6/6 is Mendocino at
// steppings 0 and 5 and Dixon at steppings Ah-Fh (Intel's Celeron and Mobile
// Pentium II specification updates), otherwise just P6.
export function coreOf(cpu) {
  const entry = cores[cpu.vendor]?.[`${cpu.family}/${cpu.model}`];
  if (!entry) return [null, null];
  if (cpu.vendor === "GenuineIntel" && cpu.family === 6 && cpu.model === 6) {
    if (cpu.stepping === 0 || cpu.stepping === 5) return ["Mendocino", 1998];
    if (cpu.stepping >= 0xa) return ["Dixon", 1999];
    return ["P6", entry[1]];
  }
  return entry;
}
