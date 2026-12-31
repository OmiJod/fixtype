import { readFileSync } from "node:fs";
import { beforeEach, expect, test, vi } from "vitest";

const page = readFileSync("website/index.html", "utf8");
const $ = (selector) => document.querySelector(selector);
const shown = () =>
  Object.fromEntries(
    [...document.querySelectorAll("#stats dl > div:not([hidden]) dd")].map((e) => [e.dataset.stat, e.textContent]),
  );

const REPO = { stargazers_count: 1234, forks_count: 0, pushed_at: "2027-01-05T10:00:00Z" };
const RELEASES = [{ assets: [{ download_count: 40 }, { download_count: 2 }] }, { assets: [{ download_count: 8 }] }];
const ALL = { repoPublic: true, goatcounter: "mycode" };

let answers;
let loadStats;

beforeEach(async () => {
  document.documentElement.innerHTML = page.replace(/<script.*?<\/script>/g, "");
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url) => {
      const body = url.includes("goatcounter") ? answers.visits : url.includes("/releases") ? answers.releases : answers.repo;
      return { ok: !!body, status: body ? 200 : 404, json: async () => body };
    }),
  );
  // The page loads its own numbers when it opens. Let that finish without any answers.
  answers = {};
  vi.resetModules();
  ({ loadStats } = await import("./site.js"));
  await new Promise((resolve) => setTimeout(resolve));
  fetch.mockClear();
  answers = { repo: REPO, releases: RELEASES, visits: { count: "1,024" } };
});

test("asks nobody for numbers until launch", async () => {
  await loadStats({ repoPublic: false, goatcounter: "" });
  expect(fetch).not.toHaveBeenCalled();
  expect(shown()).toEqual({});
});

test("shows every number that loads", async () => {
  await loadStats(ALL);
  expect(shown()).toEqual({ visits: "1,024", downloads: "50", stars: "1,234", forks: "0", updated: "5 Jan 2027" });
  expect($("#counting").hidden).toBe(false);
});

test("hides only the numbers that fail", async () => {
  answers.repo = null;
  await loadStats(ALL);
  expect(shown()).toEqual({ visits: "1,024", downloads: "50" });
});

test("shows no download count before the first release", async () => {
  answers.releases = [];
  await loadStats(ALL);
  expect(shown()).not.toHaveProperty("downloads");
});

test("hides the whole section when nothing loads", async () => {
  for (const note of document.querySelectorAll("#stats .todo")) note.remove();
  answers = {};
  await loadStats(ALL);
  expect($("#stats").hidden).toBe(true);
});
