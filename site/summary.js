import { cpuName, generationOf } from "./names.js";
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

function addReport(rows, report) {
  const cpu = report.run.cpu;
  let name = cpuName(cpu);
  let { name: generation, introduced } = generationOf(cpu);
  if (report.identified) ({ name, generation, introduced } = report.identified);
  const id = [cpu.vendor, cpu.family, cpu.model, name, generation].join("|");
  const row = rows.get(id) ?? {
    vendor: cpu.vendor,
    family: cpu.family,
    model: cpu.model,
    name,
    generation,
    introduced,
    runs: 0,
    tests: 0,
    differences: 0,
    flags: 0,
  };
  let tests = 0;
  let differences = 0;
  let flags = 0;
  for (const op of instructions) {
    tests += report.counts[op].comparisons;
    differences += report.counts[op].mismatches;
    flags += report.counts[op].mismatch_kinds.status_only;
  }
  const shared = Object.values(report.shared);
  tests += shared.length;
  differences += shared.filter((result) => result?.matches === false).length;
  flags += shared.filter(
    (result) => result?.mismatch_kind === "status_only",
  ).length;
  row.runs++;
  row.tests += tests;
  row.differences += differences;
  row.flags += flags;
  rows.set(id, row);
}

export async function writeSummary(bucket) {
  const rows = new Map();
  const files = new Set();
  let cursor;
  do {
    const page = await bucket.list({ cursor });
    const texts = await Promise.all(
      page.objects
        .filter(({ key }) => key.endsWith(".jsn"))
        .map(({ key }) =>
          bucket
            .get(key)
            .then((object) => object.text())
            .catch(() => null),
        ),
    );
    for (const text of texts) {
      if (text === null) continue;
      let report;
      try {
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

  const rank = (row) =>
    row.generation === null ? 2 : row.introduced === null ? 1 : 0;
  const processors = [...rows.values()].sort(
    (a, b) =>
      rank(a) - rank(b) ||
      (a.introduced ?? 0) - (b.introduced ?? 0) ||
      a.family - b.family ||
      a.model - b.model ||
      (a.name ?? "").localeCompare(b.name ?? "", "en", { numeric: true }),
  );
  await bucket.put(
    summaryKey,
    JSON.stringify({ updated: new Date().toISOString(), processors }),
    {
      httpMetadata: { contentType: "application/json" },
    },
  );
}
