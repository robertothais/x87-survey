import { generations } from "./generations.js";

const familyModel = (cpu) => `${cpu.family}/${cpu.model}`;

const table = (entries) => new Map(Object.entries(entries));

const invert = (groups) =>
  new Map(
    Object.entries(groups).flatMap(([value, keys]) =>
      keys.map((key) => [key, value]),
    ),
  );

const vendorNames = table({
  GenuineIntel: "Intel",
  AuthenticAMD: "AMD",
  CyrixInstead: "Cyrix",
  CentaurHauls: "Centaur",
  RiseRiseRise: "Rise",
  "Geode by NSC": "National Semiconductor",
  GenuineTMx86: "Transmeta",
});

// Models a vendor sold as several products are left out.
const familyModelNames = table({
  GenuineIntel: invert({
    Pentium: ["5/0", "5/1", "5/2"],
    "Pentium OverDrive": ["5/3"],
    "Pentium MMX": ["5/4"],
    "Mobile Pentium": ["5/7"],
    "Mobile Pentium MMX": ["5/8"],
    "Pentium Pro": ["6/1"],
    "Pentium II": ["6/3"],
    "Pentium III Xeon": ["6/10"],
  }),
  AuthenticAMD: invert({
    // 4/8 and 4/9 are also the Am5x86-150 (AMD publication 19720, Table 3-3).
    Am486: ["4/3", "4/7"],
    Am5x86: ["4/14", "4/15"],
  }),
  CyrixInstead: invert({
    "6x86": ["5/2", "5/3"],
    MediaGXm: ["5/4"],
    "6x86MX": ["6/0"],
  }),
  CentaurHauls: invert({
    "WinChip C6": ["5/4"],
  }),
  RiseRiseRise: invert({
    mP6: ["5/0", "5/2"],
  }),
});

// Brand index values from CPUID leaf 1, EBX bits 7-0, defined from the
// Pentium III, model 8 (Intel AP-485, Table 9).
const brandIndexes = new Map([
  [1, "Celeron"],
  [2, "Pentium III"],
  [3, "Pentium III Xeon"],
  [4, "Pentium III"],
  [6, "Mobile Pentium III-M"],
  [7, "Mobile Celeron"],
]);

// L2 sizes in KB of the CPUID leaf 2 descriptors, as in runner/src/cpu.rs.
const l2Sizes = invert({
  0: [0x40],
  128: [0x39, 0x3b, 0x41, 0x79],
  192: [0x3a],
  256: [0x21, 0x3c, 0x3f, 0x42, 0x7a, 0x82],
  384: [0x3d],
  512: [0x3e, 0x43, 0x7b, 0x7f, 0x80, 0x83, 0x86],
  1024: [0x44, 0x78, 0x7c, 0x84, 0x87],
  2048: [0x45, 0x7d, 0x85],
  3072: [0x48],
  6144: [0x4e],
});

// In leaf 2, a register with bit 31 set holds no descriptors, and the low byte
// of EAX is a count.
function l2Size(registers) {
  let largest;
  registers.forEach((hex, i) => {
    const register = parseInt(hex, 16);
    if (register >>> 31) return;
    for (let byte = i === 0 ? 1 : 0; byte < 4; byte++) {
      const size = l2Sizes.get((register >>> (8 * byte)) & 0xff);
      if (size !== undefined) largest = Math.max(largest ?? 0, Number(size));
    }
  });
  return largest;
}

// Family 6 models sold under several names, told apart by L2 size.
function cacheName(model, l2) {
  switch (model) {
    case 5:
      if (l2 === 0) return "Celeron";
      if (l2 >= 1024) return "Pentium II Xeon";
      return "Pentium II, Pentium II Xeon";
    // Steppings Ah-Fh, where no desktop Celeron is (Intel 243748) and every Mobile
    // Celeron has 128K (Intel 244444).
    case 6:
      if (l2 === 128) return "Mobile Celeron";
      if (l2 === 256) return "Mobile Pentium II";
      break;
    case 7:
      if (l2 >= 1024) return "Pentium III Xeon";
      return "Pentium III, Pentium III Xeon";
    case 8:
      if (l2 === 128) return "Celeron";
      break;
  }
}

function processorType(cpu) {
  if (cpu.processor_info)
    return (parseInt(cpu.processor_info[0], 16) >> 12) & 3;
}

// Intel AP-485, section 3.2.
function intelName(cpu) {
  const { family, model, stepping, processor_info, cache_descriptors } = cpu;
  if (family === 4) return "486";
  // Family 6, model 6 below stepping Ah is a Celeron (Intel Mobile Pentium II
  // datasheet, section 2.4).
  if (family === 6 && model === 6 && stepping < 0xa) return "Celeron";
  // Type 1 on model 3 is the Pentium II OverDrive (AP-485, Table 4).
  if (family === 6 && model === 3 && processorType(cpu) === 1)
    return "Pentium II OverDrive";
  if (family === 6 && model >= 8 && processor_info) {
    const index = parseInt(processor_info[1], 16) & 0xff;
    // Index 3 on model 11, stepping 1 is a Celeron (AP-485, Table 9).
    if (index === 3 && model === 11 && stepping === 1) return "Celeron";
    const brand = brandIndexes.get(index);
    if (brand) return brand;
  }
  const l2 = cache_descriptors ? l2Size(cache_descriptors) : undefined;
  if (family === 6 && l2 !== undefined) {
    const name = cacheName(model, l2);
    if (name) return name;
  }
  return familyModelNames.get("GenuineIntel").get(familyModel(cpu));
}

// The AMD names follow AMD publication 20734, Table 6.
const brandNames = table({
  "amd-k6tm w/ multimedia extensions": "AMD-K6",
  "amd-k6(tm) w/ multimedia extensions": "AMD-K6",
  "amd-k6(tm) 3d processor": "AMD-K6-2",
  "amd-k6(tm) 3d+ processor": "AMD-K6-III",
  "amd-k7(tm) processor": "AMD Athlon",
  "cyrix mediagxtm mmxtm enhanced": "Cyrix MediaGX MMX Enhanced",
  "geode(tm) integrated processor by national semi":
    "National Semiconductor Geode",
  "geode(tm) integrated processor by amd pcs": "AMD Geode",
});

function brandName(brand) {
  // A brand string ends at its first NUL. The Steam Deck's APU leaves firmware
  // text after it.
  brand = brand.split("\0")[0];
  const known = brandNames.get(brand.trim().toLowerCase());
  if (known) return known;
  const name = brand
    .replace(/\((R|TM)\)/gi, "")
    .replace(/@.*$|\([^)]*[GM]Hz[^)]*\)|[\d.]+\s*[GM]Hz/gi, "")
    .replace(/\bCPU\b/g, "")
    .replace(
      /\s(?:(?:with|w\/|\+)\s+(?:AMD\s+)?Radeon\b|Radeon\s+R\d+E?$|(?:Radeon\s+)?R\d+E?,).*$/i,
      "",
    )
    .replace(
      /\s(\d+-Core|(?:Dual|Quad|Six|Eight)[- ]Core)?\s*Processor\b/gi,
      "",
    )
    .replace(/\s+/g, " ")
    .trim()
    .replace(/^\d+(?:st|nd|rd|th) Gen /, "")
    // Xeon E-2400 brand strings repeat the E: "Intel(R) Xeon(R) E E-2414".
    .replace(/\bXeon E E-/, "Xeon E-");
  // Google Cloud's Emerald Rapids machines report the brand string in capitals.
  if (!name.startsWith("INTEL ")) return name;
  return name.replace(
    /\b([A-Z])([A-Z]+)\b/g,
    (_, first, rest) => first + rest.toLowerCase(),
  );
}

export function cpuName(cpu) {
  if (cpu.brand?.trim()) return brandName(cpu.brand) || null;
  if (!cpu.vendor) return "CPUID unavailable";
  const vendor = vendorNames.get(cpu.vendor) ?? cpu.vendor;
  const name =
    cpu.vendor === "GenuineIntel"
      ? intelName(cpu)
      : familyModelNames.get(cpu.vendor)?.get(familyModel(cpu));
  return name ? `${vendor} ${name}` : vendor;
}

// Intel family 6, model 6 is the desktop Celeron at steppings 0 and 5 (Intel
// 243748) and the Mobile Celeron and Mobile Pentium II at Ah-Fh (Intel 244444,
// Mobile Pentium II datasheet). The desktop Celeron is the Mendocino die; both
// mobile parts are Dixon (Microprocessor Report, January 25, 1999). Model 3 at
// type 0 is the Pentium II (AP-485, Table 4), the Klamath (Linux intel-family.h).
// Family 5, model 2 at steppings Bh (cB1) and Ch (cC0) is the P54CS
// (Microprocessor Report, December 4 and 25, 1995; Intel 242480). Family 6,
// model 158 at steppings Ah-Dh is Coffee Lake (Linux intel-family.h), first
// launched in October 2017 (Intel ARK). Family 6, model 85 at steppings 5-7 is
// Cascade Lake and at Ah-Bh Cooper Lake (Linux intel-family.h), first launched
// in April 2019 and June 2020 (Intel ARK). Centaur family 6, model 7 at
// steppings 0-7 is Samuel 2 and at 8-Fh Ezra (Linux longhaul.c), both first
// launched in 2001.
const generation = (name, introduced) => ({ name, introduced });

export function generationOf(cpu) {
  if (
    cpu.vendor === "GenuineIntel" &&
    familyModel(cpu) === "5/2" &&
    (cpu.stepping === 0xb || cpu.stepping === 0xc)
  )
    return generation("P54CS", 1995);
  if (cpu.vendor === "GenuineIntel" && familyModel(cpu) === "6/6") {
    if (cpu.stepping === 0 || cpu.stepping === 5)
      return generation("Mendocino", 1998);
    if (cpu.stepping >= 0xa) return generation("Dixon", 1999);
  }
  if (
    cpu.vendor === "GenuineIntel" &&
    familyModel(cpu) === "6/3" &&
    processorType(cpu) === 0
  )
    return generation("Klamath", 1997);
  if (
    cpu.vendor === "GenuineIntel" &&
    familyModel(cpu) === "6/158" &&
    cpu.stepping >= 0xa &&
    cpu.stepping <= 0xd
  )
    return generation("Coffee Lake", 2017);
  if (cpu.vendor === "GenuineIntel" && familyModel(cpu) === "6/85") {
    if (cpu.stepping >= 5 && cpu.stepping <= 7)
      return generation("Cascade Lake", 2019);
    if (cpu.stepping === 0xa || cpu.stepping === 0xb)
      return generation("Cooper Lake", 2020);
  }
  if (cpu.vendor === "CentaurHauls" && familyModel(cpu) === "6/7")
    return cpu.stepping < 8
      ? generation("Samuel 2", 2001)
      : generation("Ezra", 2001);
  const [name, introduced] = generations
    .get(cpu.vendor)
    ?.get(familyModel(cpu)) ?? [null, null];
  return generation(name, introduced);
}
