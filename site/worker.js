import { frontPage, resultsPage } from "./pages.js";
import { instructions, isSurveyReport } from "./report.js";
import { countReports, writeSummary } from "./summary.js";

const maxBytes = 512 * 1024;

async function submissionCount(bucket) {
  const count = await countReports(bucket);
  return Response.json({ count }, { headers: { "Cache-Control": "no-store" } });
}

// Stores an uploaded report under a new name.
async function submit(request, env) {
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
}

export default {
  async scheduled(_, env, ctx) {
    ctx.waitUntil(writeSummary(env.RESULTS));
  },

  async fetch(request, env) {
    const path = new URL(request.url).pathname;
    const reading = request.method === "GET" || request.method === "HEAD";
    if (path === "/" && reading) return frontPage(request, env);
    if (path === "/results" && reading) return resultsPage(request, env);
    if (path === "/submission-count" && request.method === "GET") {
      return submissionCount(env.RESULTS);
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
    return submit(request, env);
  },
};
