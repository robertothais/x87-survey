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

async function submissionCount(request, bucket, ctx) {
  const cacheKey = new Request(new URL("/submission-count", request.url));
  const cached = await caches.default.match(cacheKey);
  if (cached) return cached;

  let count = 0;
  let cursor;
  do {
    const page = await bucket.list({ cursor });
    count += page.objects.filter(({ key }) => key.endsWith(".jsn")).length;
    cursor = page.truncated ? page.cursor : undefined;
  } while (cursor);

  const response = Response.json(
    { count },
    { headers: { "Cache-Control": "public, max-age=300" } },
  );
  ctx.waitUntil(caches.default.put(cacheKey, response.clone()));
  return response;
}

export default {
  async fetch(request, env, ctx) {
    const path = new URL(request.url).pathname;
    if (path === "/submission-count" && request.method === "GET") {
      return submissionCount(request, env.RESULTS, ctx);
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
