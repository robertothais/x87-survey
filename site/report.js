// The report format written by runner/src/report.rs.
import * as z from "zod/mini";

export const instructions = [
  "Fsin",
  "Fcos",
  "Fsincos",
  "Fptan",
  "Fpatan",
  "F2xm1",
  "Fyl2x",
  "Fyl2xp1",
];

// EXAMPLE_LIMIT in runner/src/report.rs.
const exampleLimit = 32;

const hex = (digits) =>
  z.string().check(z.regex(new RegExp(`^[0-9a-f]{${digits}}$`)));
const count = z.int().check(z.nonnegative());
const sum = (values) => values.flat().reduce((total, n) => total + n, 0);

// CPUID leaf 1 EAX, as runner/src/cpu.rs decodes it.
function signature(eax) {
  const base = (eax >>> 8) & 15;
  const family = base === 15 ? base + ((eax >>> 20) & 255) : base;
  let model = (eax >>> 4) & 15;
  if (base === 6 || base === 15) model |= ((eax >>> 16) & 15) << 4;
  return [family, model, eax & 15];
}

// Absent in reports from older runners.
const registers = z.optional(
  z.nullable(z.tuple([hex(8), hex(8), hex(8), hex(8)])),
);

const cpu = z
  .strictObject({
    vendor: z.string(),
    // The largest values CPUID's family, model and stepping fields encode.
    family: count.check(z.lte(270)),
    model: count.check(z.lte(255)),
    stepping: count.check(z.lte(15)),
    brand: z.nullable(z.string()),
    microcode: z.nullable(z.string()),
    virtualization: z.enum(["hypervisor detected", "translated", "unknown"]),
    processor_info: registers,
    cache_descriptors: registers,
  })
  .check(
    z.refine(
      (cpu) =>
        cpu.processor_info == null ||
        signature(parseInt(cpu.processor_info[0], 16)).join() ===
          [cpu.family, cpu.model, cpu.stepping].join(),
    ),
  );

const observation = z.strictObject({
  st0: hex(20),
  st1: z.nullable(hex(20)),
  status: hex(4),
});

const sharedResult = z
  .strictObject({
    matches: z.boolean(),
    mismatch_kind: z.optional(z.enum(["value_only", "status_only", "both"])),
    status_mask: hex(4),
    actual: observation,
  })
  .check(z.refine((r) => r.matches === (r.mismatch_kind === undefined)));

const byRoundingAndClass = z
  .array(z.array(count).check(z.length(9)))
  .check(z.length(4));

const counts = z
  .strictObject({
    comparisons: count,
    mismatches: count,
    mismatch_kinds: z.strictObject({
      value_only: count,
      status_only: count,
      both: count,
    }),
    classes: z.array(z.string()).check(z.length(9)),
    comparisons_by_rounding_and_class: byRoundingAndClass,
    mismatches_by_rounding_and_class: byRoundingAndClass,
  })
  .check(
    z.refine((c) => {
      const compared = c.comparisons_by_rounding_and_class;
      const mismatched = c.mismatches_by_rounding_and_class;
      return (
        c.comparisons === sum(compared) &&
        c.mismatches === sum(Object.values(c.mismatch_kinds)) &&
        c.mismatches === sum(mismatched) &&
        mismatched.every((row, r) => row.every((n, i) => n <= compared[r][i]))
      );
    }),
  );

const mismatch = z.strictObject({
  index: count,
  op: z.enum(instructions),
  x: hex(20),
  y: hex(20),
  control_word: hex(4),
  status_mask: hex(4),
  expected: observation,
  actual: observation,
});

const surveyReport = z
  .strictObject({
    run: z.strictObject({
      runner: z.string(),
      build: z.string(),
      shared_corpus: count,
      softfpu: z.string(),
      softfpu_commit: hex(40),
      seed: hex(16),
      elapsed_ms: count,
      cpu,
    }),
    shared: z.record(z.string().check(z.regex(/^\d+$/)), sharedResult),
    counts: z.strictObject(
      Object.fromEntries(instructions.map((name) => [name, counts])),
    ),
    mismatches: z.array(mismatch),
    // Added by hand to stored reports from CPUs without CPUID. Uploads can't
    // include it.
    identified: z.optional(
      z.strictObject({
        name: z.string(),
        generation: z.string(),
        introduced: count,
      }),
    ),
  })
  .check(
    z.refine((report) =>
      instructions.every(
        (name) =>
          report.mismatches.filter((m) => m.op === name).length ===
          Math.min(exampleLimit, report.counts[name].mismatches),
      ),
    ),
  );

export const isSurveyReport = (report) =>
  surveyReport.safeParse(report).success;
