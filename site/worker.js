const maxBytes = 512 * 1024;
const instructions = [
  "Fsin",
  "Fcos",
  "Fsincos",
  "Fptan",
  "Fpatan",
  "F2xm1",
  "Fyl2x",
  "Fyl2xp1",
];

function isRecord(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function isSurveyReport(report) {
  const run = report?.run;
  return (
    typeof run?.runner === "string" &&
    typeof run.cpu?.vendor === "string" &&
    typeof run.seed === "string" &&
    /^[0-9a-f]{16}$/.test(run.seed) &&
    Number.isInteger(run.shared_corpus) &&
    isRecord(report.shared) &&
    instructions.every(
      (name) =>
        Number.isSafeInteger(report.counts?.[name]?.comparisons) &&
        report.counts[name].comparisons >= 0,
    ) &&
    Array.isArray(report.mismatches)
  );
}

async function submissionCount(bucket) {
  let count = 0;
  let cursor;
  do {
    const page = await bucket.list({ cursor });
    count += page.objects.filter(({ key }) => key.endsWith(".jsn")).length;
    cursor = page.truncated ? page.cursor : undefined;
  } while (cursor);

  return Response.json({ count }, { headers: { "Cache-Control": "no-store" } });
}

// Names for processors that report no brand string, by CPUID family and
// model. Each name holds for every product that reports those numbers, so
// models shared by several product lines list them all. Processors since
// about 2000 report a brand string, so the tables won't need new entries.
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
    "6/5": "Pentium II or Celeron",
    "6/6": "Celeron or Mobile Pentium II",
    "6/7": "Pentium III",
    "6/8": "Pentium III or Celeron",
    "6/10": "Pentium III Xeon",
    "6/11": "Pentium III or Celeron",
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

function cpuName(cpu) {
  if (cpu.brand)
    return cpu.brand
      .replace(/\((R|TM)\)/gi, "")
      .replace(/\s+/g, " ")
      .trim();
  if (!cpu.vendor) return "CPUID unavailable";
  const vendor = vendors[cpu.vendor] ?? cpu.vendor;
  const name =
    cpu.vendor === "GenuineIntel"
      ? intelName(cpu)
      : legacyNames[cpu.vendor]?.[`${cpu.family}/${cpu.model}`];
  return name ? `${vendor} ${name}` : vendor;
}

const summaryKey = "summary/results.json";

// Writes one row per processor. Leaves out translated runs.
async function writeSummary(bucket) {
  const rows = new Map();
  let cursor;
  do {
    const page = await bucket.list({ cursor });
    for (const { key } of page.objects) {
      if (!key.endsWith(".jsn")) continue;
      // A report that can't be read or summed is skipped, not left to stop the
      // summary.
      let report;
      try {
        report = await (await bucket.get(key))?.json();
      } catch {
        continue;
      }
      if (
        !isSurveyReport(report) ||
        report.run.cpu.virtualization === "translated"
      )
        continue;

      const cpu = report.run.cpu;
      const name = cpuName(cpu);
      const [family, model, stepping] = cpu.vendor
        ? [cpu.family, cpu.model, cpu.stepping]
        : [null, null, null];
      const id = [name, family, model, stepping].join("|");
      const row = rows.get(id) ?? {
        name,
        vendor: cpu.vendor,
        family,
        model,
        stepping,
        runs: 0,
        tests: 0,
        differences: 0,
      };
      row.runs++;
      for (const op of instructions) {
        row.tests += report.counts[op].comparisons;
        const mismatches = report.counts[op].mismatches;
        if (Number.isSafeInteger(mismatches)) row.differences += mismatches;
      }
      rows.set(id, row);
    }
    cursor = page.truncated ? page.cursor : undefined;
  } while (cursor);

  const byNumber = (a, b) => (a ?? Infinity) - (b ?? Infinity);
  const cpus = [...rows.values()].sort(
    (a, b) =>
      a.vendor.localeCompare(b.vendor) ||
      byNumber(a.family, b.family) ||
      byNumber(a.model, b.model) ||
      byNumber(a.stepping, b.stepping) ||
      a.name.localeCompare(b.name),
  );
  await bucket.put(
    summaryKey,
    JSON.stringify({ updated: new Date().toISOString(), cpus }),
    {
      httpMetadata: { contentType: "application/json" },
    },
  );
}

async function results(bucket) {
  const summary = await bucket.get(summaryKey);
  if (!summary) return new Response("No results yet.", { status: 404 });
  return new Response(summary.body, {
    headers: {
      "Content-Type": "application/json",
      "Cache-Control": "no-store",
    },
  });
}

export default {
  async scheduled(controller, env, ctx) {
    ctx.waitUntil(writeSummary(env.RESULTS));
  },

  async fetch(request, env) {
    const path = new URL(request.url).pathname;
    if (path === "/submission-count" && request.method === "GET") {
      return submissionCount(env.RESULTS);
    }
    if (path === "/results.json" && request.method === "GET") {
      return results(env.RESULTS);
    }
    if (path !== "/submit") {
      return new Response("Page not found.", { status: 404 });
    }
    if (request.method !== "POST") {
      return new Response("Use POST to submit a result.", {
        status: 405,
        headers: { Allow: "POST" },
      });
    }
    if (
      request.headers.get("Content-Type")?.split(";")[0] !== "application/json"
    ) {
      return new Response("Choose the results.jsn file from the test.", {
        status: 415,
      });
    }

    const chunks = [];
    let size = 0;
    if (request.body) {
      for await (const chunk of request.body) {
        size += chunk.byteLength;
        if (size > maxBytes) {
          return new Response("This file is too large for a survey report.", {
            status: 413,
          });
        }
        chunks.push(chunk);
      }
    }

    const file = new Blob(chunks, { type: "application/json" });
    let report;
    try {
      report = JSON.parse(await file.text());
    } catch {
      return new Response(
        "This file isn’t valid JSON. Choose the results.jsn file from the test.",
        { status: 400 },
      );
    }
    if (!isSurveyReport(report)) {
      return new Response(
        "This file doesn’t look like an x87 Survey report. Choose results.jsn.",
        { status: 400 },
      );
    }

    if (
      Object.keys(report.shared).length === 0 &&
      instructions.every((name) => report.counts[name].comparisons === 0)
    ) {
      return new Response(
        "This report has no measurements. Let the test run a little longer before stopping it.",
        { status: 400 },
      );
    }

    await env.RESULTS.put(crypto.randomUUID() + ".jsn", file, {
      httpMetadata: { contentType: "application/json" },
    });
    return new Response(null, { status: 201 });
  },
};
