import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { readFileSync } from "node:fs";
import { afterEach, expect, test, vi } from "vitest";
import type { Draft, Settings, SettingsView, TestResult } from "./types";

const page = readFileSync("ui/settings.html", "utf8");
const defaults: Settings = {
  hotkey: "Ctrl+Alt+R",
  provider: "gemini",
  model: "",
  other_url: "http://localhost:11434/v1",
  start_with_windows: false,
};
const firstRun: SettingsView = {
  settings: defaults,
  has_gemini_key: false,
  has_other_key: false,
  first_run: true,
  problem: null,
};
const ready: SettingsView = {
  ...firstRun,
  settings: { ...defaults, model: "gemini-3.5-flash-lite" },
  has_gemini_key: true,
  first_run: false,
};

let calls: { cmd: string; args: { draft?: Draft } }[];
let testAnswer: () => Promise<TestResult>;
let saveAnswer: () => Promise<void>;

const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const input = (id: string) => $<HTMLInputElement>(id);
const save = () => $<HTMLButtonElement>("save");
const settle = () => new Promise((resolve) => setTimeout(resolve, 5));
const drafts = (cmd: string) => calls.filter((c) => c.cmd === cmd).map((c) => c.args.draft);
const click = async (id: string) => {
  $(id).click();
  await settle();
};
const type = (id: string, value: string) => {
  input(id).value = value;
  input(id).dispatchEvent(new Event("input", { bubbles: true }));
};

async function open(view: SettingsView) {
  calls = [];
  testAnswer = async () => ({ models: ["a", "b"], chosen: "b", problem: null });
  saveAnswer = async () => {};
  mockIPC((cmd, args) => {
    calls.push({ cmd, args: args as { draft?: Draft } });
    if (cmd === "load_settings") return view;
    if (cmd === "test_connection") return testAnswer();
    if (cmd === "save_settings") return saveAnswer();
  });
  document.documentElement.innerHTML = page.replace(/<script.*<\/script>/, "");
  vi.resetModules();
  await import("./settings");
  await settle();
}

afterEach(clearMocks);

test("settings has no terms, they are in the installer", async () => {
  await open(firstRun);
  expect($("form").textContent).not.toContain("Before you start");
  expect($("consent")).toBeNull();
  type("gemini-key", "key");
  await click("test");
  expect(save().disabled).toBe(false);
});

test("saving needs a successful test", async () => {
  await open(firstRun);
  type("gemini-key", "key");
  expect(save().disabled).toBe(true);
  testAnswer = async () => {
    throw { message: "Your API key didn't work", action: "settings" };
  };
  await click("test");
  expect($("test-result").textContent).toBe("Your API key didn't work");
  expect(save().disabled).toBe(true);
  testAnswer = async () => ({ models: ["a", "b"], chosen: "b", problem: null });
  await click("test");
  expect($("test-result").textContent).toBe("It works.");
  expect(input("model").value).toBe("b");
  await click("save");
  expect(drafts("save_settings")).toEqual([{ settings: { ...defaults, model: "b" }, new_key: "key" }]);
  expect(input("gemini-key").value).toBe("");
});

test("changing the key after a test needs a new test", async () => {
  await open(firstRun);
  type("gemini-key", "key");
  await click("test");
  expect(save().disabled).toBe(false);
  type("gemini-key", "different");
  expect(save().disabled).toBe(true);
});

test("a late test result for an old key is ignored", async () => {
  await open(firstRun);
  let finish!: (r: TestResult) => void;
  testAnswer = () => new Promise((resolve) => (finish = resolve));
  type("gemini-key", "key");
  await click("test");
  type("gemini-key", "different");
  finish({ models: ["a"], chosen: "a", problem: null });
  await settle();
  expect(save().disabled).toBe(true);
});

test("switching provider swaps the fields", async () => {
  await open(firstRun);
  await click("switch");
  expect($("gemini").hidden).toBe(true);
  expect($("other").hidden).toBe(false);
});

test("local provider needs no key", async () => {
  await open(firstRun);
  await click("switch");
  await click("test");
  await click("save");
  const expected = { ...defaults, provider: "other", model: "b" };
  expect(drafts("save_settings")).toEqual([{ settings: expected, new_key: null }]);
});

test("changing only the hotkey needs no test", async () => {
  await open(ready);
  expect(save().disabled).toBe(false);
  const press = (init: KeyboardEventInit) =>
    $("hotkey").dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init }));
  press({ ctrlKey: true, key: "Control", code: "ControlLeft" });
  expect(input("hotkey").value).toBe("Ctrl+Alt+R");
  press({ ctrlKey: true, shiftKey: true, key: "J", code: "KeyJ" });
  expect(input("hotkey").value).toBe("Ctrl+Shift+J");
  expect(press({ key: "Tab", code: "Tab" })).toBe(true);
  await click("save");
  expect(drafts("save_settings")).toEqual([
    { settings: { ...ready.settings, hotkey: "Ctrl+Shift+J" }, new_key: null },
  ]);
  expect($("save-result").textContent).toContain("Ctrl+Shift+J");
});

test("moving to a new provider later needs a test", async () => {
  await open(ready);
  await click("switch");
  expect(save().disabled).toBe(true);
  await click("test");
  expect(save().disabled).toBe(false);
});

test("shows save errors and startup problems", async () => {
  await open({ ...ready, problem: { message: "Hotkey is taken", action: "none" } });
  expect($("problem").textContent).toBe("Hotkey is taken");
  saveAnswer = async () => {
    throw { message: "Still taken", action: "none" };
  };
  await click("save");
  expect($("save-result").textContent).toBe("Still taken");
});

test("a used-up model can be swapped for another one", async () => {
  await open(ready);
  const problem = { message: "You've hit the limit", action: "settings" as const };
  testAnswer = async () => ({ models: ["a", "b"], chosen: "a", problem });
  await click("test");
  expect($("test-result").textContent).toBe("You've hit the limit");
  expect([...$<HTMLSelectElement>("model").options].map((o) => o.value)).toEqual(["a", "b"]);
  expect(save().disabled).toBe(true);
  $<HTMLSelectElement>("model").value = "b";
  $("model").dispatchEvent(new Event("change"));
  testAnswer = async () => ({ models: ["a", "b"], chosen: "b", problem: null });
  await click("test");
  expect(drafts("test_connection").at(-1)!.settings.model).toBe("b");
  expect(save().disabled).toBe(false);
});

test("an untested model can't be saved", async () => {
  await open(ready);
  await click("test");
  expect(save().disabled).toBe(false);
  $<HTMLSelectElement>("model").value = "a";
  $("model").dispatchEvent(new Event("change"));
  expect(save().disabled).toBe(true);
});

test("saving gemini forgets an unsaved address for another ai", async () => {
  await open({ ...ready, has_other_key: true });
  await click("switch");
  type("address", "https://new.example/v1");
  await click("switch");
  await click("save");
  await click("switch");
  expect(input("other-key").placeholder).toBe("");
});
