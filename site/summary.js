// The hourly summary of all reports, and the report count.
import { coreOf, cpuName } from "./names.js";
import { instructions, isSurveyReport } from "./report.js";

export async function countReports(bucket) {
  let count = 0;
  let cursor;
  do {
    const page = await bucket.list({ cursor });
    count += page.objects.filter(({ key }) => key.endsWith(".jsn")).length;
    cursor = page.truncated ? page.cursor : undefined;
  } while (cursor);
  return count;
}

export const summaryKey = "summary/results.json";

// Adds a report to its processor's row. Tests and differences include the
// shared reference cases.
function addReport(rows, report) {
  const cpu = report.run.cpu;
  const [core, year] = coreOf(cpu);
  const name = cpuName(cpu);
  const id = [cpu.vendor, cpu.family, cpu.model, name, core].join("|");
  const row = rows.get(id) ?? {
    vendor: cpu.vendor,
    name,
    core,
    year,
    runs: 0,
    tests: 0,
    differences: 0,
  };
  let tests = 0;
  let differences = 0;
  for (const op of instructions) {
    tests += report.counts[op].comparisons;
    differences += report.counts[op].mismatches;
  }
  const shared = Object.values(report.shared);
  tests += shared.length;
  differences += shared.filter((result) => result?.matches === false).length;
  row.runs++;
  row.tests += tests;
  row.differences += differences;
  rows.set(id, row);
}

// Writes one row per processor. Leaves out translated runs and counts a file
// uploaded more than once once.
export async function writeSummary(bucket) {
  const rows = new Map();
  const files = new Set();
  let cursor;
  do {
    const page = await bucket.list({ cursor });
    for (const { key } of page.objects) {
      if (!key.endsWith(".jsn")) continue;
      // Skip a report that can't be read or summed.
      let text;
      let report;
      try {
        text = await (await bucket.get(key)).text();
        report = JSON.parse(text);
      } catch {
        continue;
      }
      const digest = await crypto.subtle.digest(
        "SHA-256",
        new TextEncoder().encode(text),
      );
      const file = btoa(String.fromCharCode(...new Uint8Array(digest)));
      if (
        files.has(file) ||
        !isSurveyReport(report) ||
        report.run.cpu.virtualization === "translated"
      )
        continue;
      try {
        addReport(rows, report);
        files.add(file);
      } catch {
        continue;
      }
    }
    cursor = page.truncated ? page.cursor : undefined;
  } while (cursor);

  // Oldest core first; unknown cores and years last.
  const rank = (row) => (row.core === null ? 2 : row.year === null ? 1 : 0);
  const processors = [...rows.values()].sort(
    (a, b) =>
      rank(a) - rank(b) ||
      (a.year ?? 0) - (b.year ?? 0) ||
      (a.core ?? "").localeCompare(b.core ?? "") ||
      (a.name ?? "").localeCompare(b.name ?? ""),
  );
  await bucket.put(
    summaryKey,
    JSON.stringify({ updated: new Date().toISOString(), processors }),
    {
      httpMetadata: { contentType: "application/json" },
    },
  );
}
