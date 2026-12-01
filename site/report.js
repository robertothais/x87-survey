// The report format written by runner/src/report.rs, and its validation. The
// upload handler and the summary accept the same reports.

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

function isRecord(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

const isCount = (value) => Number.isSafeInteger(value) && value >= 0;

// CPUID registers as four 8-digit hex strings, or absent in older reports.
const isRegisters = (value) =>
  value == null ||
  (Array.isArray(value) &&
    value.length === 4 &&
    value.every((r) => typeof r === "string" && /^[0-9a-f]{8}$/i.test(r)));

export function isSurveyReport(report) {
  const run = report?.run;
  const cpu = run?.cpu;
  return (
    typeof run?.runner === "string" &&
    typeof run.seed === "string" &&
    /^[0-9a-f]{16}$/.test(run.seed) &&
    Number.isInteger(run.shared_corpus) &&
    typeof cpu?.vendor === "string" &&
    isCount(cpu.family) &&
    isCount(cpu.model) &&
    isCount(cpu.stepping) &&
    (cpu.brand == null || typeof cpu.brand === "string") &&
    isRegisters(cpu.processor_info) &&
    isRegisters(cpu.cache_descriptors) &&
    isRecord(report.shared) &&
    Object.values(report.shared).every(
      (result) => isRecord(result) && typeof result.matches === "boolean",
    ) &&
    instructions.every((name) => {
      const count = report.counts?.[name];
      return (
        isCount(count?.comparisons) &&
        isCount(count.mismatches) &&
        count.mismatches <= count.comparisons
      );
    }) &&
    Array.isArray(report.mismatches)
  );
}
