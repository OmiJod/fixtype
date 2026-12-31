import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { readFileSync } from "node:fs";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { PopupState, Rewrite, UiError } from "./types";

const page = readFileSync("ui/popup.html", "utf8");
const four: Rewrite[] = [
  { style: "professional", text: "Pro text" },
  { style: "casual", text: "Casual text" },
  { style: "social", text: "Social text" },
  { style: "polite", text: "Polite text" },
];

let calls: { cmd: string; args: unknown }[];
let state: PopupState;
let answer: () => Promise<Rewrite[]>;
let replaceAnswer: () => Promise<void>;

const $ = (id: string) => document.getElementById(id)!;
const sent = (cmd: string) => calls.filter((c) => c.cmd === cmd).map((c) => c.args);
const settle = () => new Promise((resolve) => setTimeout(resolve, 5));
const click = async (id: string) => {
  $(id).click();
  await settle();
};
const cards = () => [...document.querySelectorAll<HTMLElement>("#results li")];
const fail = (action: UiError["action"]) => async () => {
  throw { message: "It broke", action } satisfies UiError;
};

beforeEach(async () => {
  calls = [];
  state = { session: 1, error: null };
  answer = async () => four;
  replaceAnswer = async () => {};
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === "popup_state") return state;
      if (cmd === "rewrite") return answer();
      if (cmd === "replace_with") return replaceAnswer();
    },
    { shouldMockEvents: true },
  );
  document.documentElement.innerHTML = page.replace(/<script.*<\/script>/, "");
  vi.resetModules();
  await import("./popup");
  await settle();
});

afterEach(() => {
  clearMocks();
  document.onkeydown = null;
});

test("sends nothing until a choice is made", async () => {
  await emit("new-session");
  await settle();
  expect(sent("rewrite")).toEqual([]);
});

test("shows all styles with replace and copy", async () => {
  await click("style");
  expect(sent("rewrite")).toEqual([{ session: 1, action: "writing_style" }]);
  expect(cards().map((c) => c.querySelector("h2")!.textContent)).toEqual([
    "Professional",
    "Casual",
    "Social",
    "Polite",
  ]);
  expect(cards().map((c) => c.querySelector("p")!.textContent)).toEqual(four.map((r) => r.text));
  for (const card of cards()) {
    expect([...card.querySelectorAll("button")].map((b) => b.textContent)).toEqual(["Copy", "Replace"]);
  }
});

test("replace and copy send the style, never text", async () => {
  await click("style");
  const [copy, replace] = cards()[1]!.querySelectorAll("button");
  copy!.click();
  await settle();
  expect(copy!.textContent).toBe("Copied");
  replace!.click();
  replace!.click();
  await settle();
  expect(sent("copy_result")).toEqual([{ session: 1, style: "casual" }]);
  expect(sent("replace_with")).toEqual([{ session: 1, style: "casual" }]);
});

test("shows ai output as text", async () => {
  const nasty = "<img src=x onerror=alert(1)>";
  answer = async () => [{ style: "fixed", text: nasty }];
  await click("fix");
  expect(cards()[0]!.querySelector("p")!.textContent).toBe(nasty);
  expect(document.querySelector("img")).toBeNull();
});

test("new hotkey press clears old results", async () => {
  await click("style");
  state = { session: 2, error: null };
  await emit("new-session");
  await settle();
  expect(cards()).toEqual([]);
  await click("fix");
  expect(sent("rewrite").at(-1)).toEqual({ session: 2, action: "fix_grammar" });
});

test("a late answer for an old popup is ignored", async () => {
  let finish!: (r: Rewrite[]) => void;
  answer = () => new Promise((resolve) => (finish = resolve));
  await click("style");
  expect($("loading").hidden).toBe(false);
  state = { session: 2, error: null };
  await emit("new-session");
  await settle();
  finish(four);
  await settle();
  expect(cards()).toEqual([]);
});

test("a late answer for the first choice does not replace the second", async () => {
  const finish: ((r: Rewrite[]) => void)[] = [];
  answer = () => new Promise((resolve) => finish.push(resolve));
  await click("style");
  await click("fix");
  finish[1]!([{ style: "fixed", text: "Fixed text" }]);
  await settle();
  finish[0]!(four);
  await settle();
  expect(cards().map((c) => c.querySelector("p")!.textContent)).toEqual(["Fixed text"]);
});

test("escape closes and blur does not", async () => {
  window.dispatchEvent(new Event("blur"));
  await settle();
  expect(sent("close_popup")).toEqual([]);
  document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  await settle();
  expect(sent("close_popup")).toHaveLength(1);
  await click("close");
  expect(sent("close_popup")).toHaveLength(2);
});

test("retry repeats the last action", async () => {
  answer = fail("retry");
  await click("style");
  expect($("error-text").textContent).toBe("It broke");
  expect($("loading").hidden).toBe(true);
  answer = async () => four;
  await click("error-button");
  expect(sent("rewrite")).toHaveLength(2);
  expect(cards()).toHaveLength(4);
  expect($("error").hidden).toBe(true);
});

test("settings error opens settings", async () => {
  answer = fail("settings");
  await click("fix");
  await click("error-button");
  expect(sent("open_settings")).toHaveLength(1);
});

test("capture error hides the choices", async () => {
  state = { session: 2, error: { message: "Select some text first", action: "none" } };
  await emit("new-session");
  await settle();
  expect($("error-text").textContent).toBe("Select some text first");
  expect($("error-button").hidden).toBe(true);
  expect($("fix").hidden && $("style").hidden).toBe(true);
  expect($("close").hidden).toBe(false);
});

test("a failed replace keeps the results and can be tried again", async () => {
  replaceAnswer = fail("none");
  await click("style");
  const replace = cards()[0]!.querySelectorAll("button")[1]!;
  replace.click();
  await settle();
  expect($("error-text").textContent).toBe("It broke");
  expect(cards()).toHaveLength(4);
  replace.click();
  await settle();
  expect(sent("replace_with")).toHaveLength(2);
});
