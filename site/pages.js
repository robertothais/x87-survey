// The front page and the results page, filled in by the Worker.
import { countReports, summaryKey } from "./summary.js";

const compact = new Intl.NumberFormat("en", {
  notation: "compact",
  maximumSignificantDigits: 3,
});
const grouped = new Intl.NumberFormat("en");

function escapeHtml(text) {
  return String(text).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
}

function percent(row) {
  if (!row.differences) return "0%";
  const share = (row.differences / row.tests) * 100;
  if (share < 0.01) return "<0.01%";
  return `${share.toFixed(share < 0.1 ? 2 : 1)}%`;
}

// Builds a results table. Every value is escaped, since processor names come
// from uploaded reports.
function resultsTable(rows, differences, total) {
  const columns = [
    ["Processor", (row) => row.name ?? "–"],
    ["Core", (row) => row.core ?? "–"],
    ["Since", (row) => row.year ?? "–", "num"],
    ["Runs", (row) => grouped.format(row.runs), "num"],
    ["Tests", (row) => compact.format(row.tests), "num"],
    ["Differences", differences, "num"],
  ];
  const cell = (tag, kind, text) =>
    `<${tag}${kind ? ` class="${kind}"` : ""}>${escapeHtml(text)}</${tag}>`;
  const line = (row) =>
    `<tr>${columns.map(([, value, kind]) => cell("td", kind, value(row))).join("")}</tr>`;
  const head = columns.map(([title, , kind]) => cell("th", kind, title));
  return (
    `<table><thead><tr>${head.join("")}</tr></thead>` +
    `<tbody>${rows.map(line).join("")}</tbody>` +
    (total ? `<tfoot>${line(total)}</tfoot>` : "") +
    "</table>"
  );
}

// Pages filled in from R2 change with every upload, so they aren't cached.
function uncached(response) {
  const headers = new Headers(response.headers);
  headers.set("Cache-Control", "no-store");
  headers.delete("ETag");
  return new Response(response.body, { status: response.status, headers });
}

// The front page with the current number of reports.
export async function frontPage(request, env) {
  const page = await env.ASSETS.fetch(request);
  let count;
  try {
    count = await countReports(env.RESULTS);
  } catch {
    return page;
  }
  const rewriter = new HTMLRewriter().on("#submission-count", {
    element(element) {
      element.setInnerContent(`${grouped.format(count)} reports submitted`);
      element.removeAttribute("hidden");
    },
  });
  return uncached(rewriter.transform(page));
}

// The results page with the tables from the hourly summary.
export async function resultsPage(request, env) {
  const page = await env.ASSETS.fetch(new URL("/results", request.url));
  const rewriter = new HTMLRewriter();
  const show = (selector, html) =>
    rewriter
      .on(selector, {
        element(element) {
          element.removeAttribute("hidden");
        },
      })
      .on(`${selector} .table`, {
        element(element) {
          element.setInnerContent(html, { html: true });
        },
      });
  const updated = (text) =>
    rewriter.on("#updated", {
      element(element) {
        element.setInnerContent(text);
      },
    });

  let summary;
  try {
    summary = await (await env.RESULTS.get(summaryKey))?.json();
  } catch {
    summary = null;
  }
  if (!Array.isArray(summary?.processors)) {
    updated("Results aren’t available right now.");
    return uncached(rewriter.transform(page));
  }

  const sum = (rows, field) =>
    rows.reduce((total, row) => total + row[field], 0);
  // The Intel heading already says Intel.
  const intel = summary.processors
    .filter((row) => row.vendor === "GenuineIntel")
    .map((row) => ({
      ...row,
      name: row.name.replace(/^Intel( |$)/, "") || null,
    }));
  const others = summary.processors.filter(
    (row) => row.vendor !== "GenuineIntel",
  );
  if (intel.length) {
    const total = {
      name: "Total",
      core: "",
      year: "",
      runs: sum(intel, "runs"),
      tests: sum(intel, "tests"),
      differences: sum(intel, "differences"),
    };
    show(
      "#intel",
      resultsTable(intel, (row) => grouped.format(row.differences), total),
    );
  }
  if (others.length) show("#others", resultsTable(others, percent));
  const time = new Date(summary.updated).toLocaleString("en", {
    dateStyle: "medium",
    timeStyle: "short",
    timeZone: "UTC",
  });
  updated(`Updated ${time} UTC.`);
  return uncached(rewriter.transform(page));
}
