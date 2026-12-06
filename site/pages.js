import { countReports, summaryKey } from "./summary.js";

const compact = new Intl.NumberFormat("en", {
  notation: "compact",
  maximumSignificantDigits: 3,
});
const grouped = new Intl.NumberFormat("en");

function escapeHtml(text) {
  return String(text).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
}

function percent(count, row) {
  if (!count) return "0%";
  const share = (count / row.tests) * 100;
  if (share < 0.01) return "<0.01%";
  return `${share.toFixed(share < 0.1 ? 2 : 1)}%`;
}

function resultsTable(rows, format, total) {
  const columns = [
    ["CPU", (row) => row.name ?? "–"],
    ["Generation", (row) => row.generation ?? "–"],
    ["Introduced", (row) => row.introduced ?? "–", "num"],
    ["Runs", (row) => grouped.format(row.runs), "num"],
    ["Tests", (row) => compact.format(row.tests), "num"],
    ["Differences", (row) => format(row.differences, row), "num"],
    [
      "Flags only",
      (row) => (row.flags === null ? "–" : format(row.flags, row)),
      "num",
    ],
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

function uncached(response) {
  const headers = new Headers(response.headers);
  headers.set("Cache-Control", "no-store");
  headers.delete("ETag");
  return new Response(response.body, { status: response.status, headers });
}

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
  // Accept the old field names until the hourly summary has been regenerated.
  const processors = summary.processors.map((row) => ({
    ...row,
    generation: row.generation ?? row.core ?? null,
    introduced: row.introduced ?? row.year ?? null,
    flags: row.flags ?? null,
  }));
  const byVendor = (vendor, prefix) =>
    processors
      .filter((row) => row.vendor === vendor)
      .map((row) => ({
        ...row,
        name: row.name?.replace(new RegExp(`^${prefix}( |$)`), "") || null,
      }));
  const intel = byVendor("GenuineIntel", "Intel");
  const amd = byVendor("AuthenticAMD", "AMD");
  const others = processors.filter(
    (row) => row.vendor !== "GenuineIntel" && row.vendor !== "AuthenticAMD",
  );
  if (intel.length) {
    const total = {
      name: "Total",
      generation: "",
      introduced: "",
      runs: sum(intel, "runs"),
      tests: sum(intel, "tests"),
      differences: sum(intel, "differences"),
      flags: intel.some((row) => row.flags === null)
        ? null
        : sum(intel, "flags"),
    };
    show(
      "#intel",
      resultsTable(intel, (count) => grouped.format(count), total),
    );
  }
  if (amd.length) show("#amd", resultsTable(amd, percent));
  if (others.length) show("#others", resultsTable(others, percent));
  const time = new Date(summary.updated).toLocaleString("en", {
    dateStyle: "medium",
    timeStyle: "short",
    timeZone: "UTC",
  });
  updated(`Updated ${time} UTC.`);
  return uncached(rewriter.transform(page));
}
