import { invoke } from "@tauri-apps/api/core";
import type { Draft, Settings, SettingsView, TestResult, UiError } from "./types";

const GEMINI_NOTICE = [
  "Selected text is sent to Google when you use FixType.",
  "On Google's free tier, that text may be used to improve Google's products and may be read by human reviewers. Don't use it on private or sensitive text.",
  "Google requires you to be 18 or older to use its API.",
];
const LOCAL_NOTICE = ["Text stays on this PC."];
const REMOTE_NOTICE = ["Selected text is sent to this address."];

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const geminiKey = $<HTMLInputElement>("gemini-key");
const otherKey = $<HTMLInputElement>("other-key");
const address = $<HTMLInputElement>("address");
const model = $<HTMLSelectElement>("model");
const consent = $<HTMLInputElement>("consent");
const hotkey = $<HTMLInputElement>("hotkey");
const autostart = $<HTMLInputElement>("autostart");
const testButton = $<HTMLButtonElement>("test");
const testResult = $("test-result");
const saveButton = $<HTMLButtonElement>("save");
const saveResult = $("save-result");

let saved = await invoke<SettingsView>("load_settings");
let provider = saved.settings.provider;
let testPassed = false;
/** Goes up when anything tested changes, so a late test result can be ignored. */
let turn = 0;

const keyInput = () => (provider === "gemini" ? geminiKey : otherKey);
const sameProvider = () =>
  !saved.first_run &&
  provider === saved.settings.provider &&
  (provider === "gemini" || address.value.trim() === saved.settings.other_url);

function isThisPc(url: string) {
  try {
    return ["localhost", "127.0.0.1", "[::1]"].includes(new URL(url).hostname);
  } catch {
    return false;
  }
}

function draft(): Draft {
  const settings: Settings = {
    hotkey: hotkey.value,
    provider,
    model: model.value,
    // An address typed but not used must not replace the saved one.
    other_url: provider === "gemini" ? saved.settings.other_url : address.value.trim(),
    start_with_windows: autostart.checked,
  };
  return { settings, new_key: keyInput().value.trim() || null };
}

function showModels(models: string[], chosen: string) {
  model.replaceChildren(...models.map((name) => new Option(name, name, false, name === chosen)));
  if (models.length === 0) model.append(new Option("Test the connection to choose a model", ""));
  model.disabled = models.length === 0;
}

function refresh() {
  const gemini = provider === "gemini";
  $("title").textContent = saved.first_run ? "Set up FixType" : "Settings";
  $("problem").hidden = !saved.problem;
  $("problem").textContent = saved.problem?.message ?? "";
  $("gemini").hidden = !gemini;
  $("other").hidden = gemini;
  geminiKey.placeholder = saved.has_gemini_key ? "Saved. Leave empty to keep it." : "";
  const keptKey = saved.has_other_key && address.value.trim() === saved.settings.other_url;
  otherKey.placeholder = keptKey ? "Saved. Leave empty to keep it." : "";
  testButton.textContent = gemini ? "Test key" : "Test connection";
  $("switch").textContent = gemini ? "Use another AI" : "Use Google Gemini";

  const lines = gemini ? GEMINI_NOTICE : isThisPc(address.value) ? LOCAL_NOTICE : REMOTE_NOTICE;
  $("notice-list").replaceChildren(
    ...lines.map((line) => {
      const item = document.createElement("li");
      item.textContent = line;
      return item;
    }),
  );
  const unchanged = sameProvider();
  $("consent-row").hidden = unchanged;
  const sameModel = model.value === saved.settings.model;
  const working = testPassed || (unchanged && sameModel && !keyInput().value);
  saveButton.disabled = !working || (!unchanged && !consent.checked);
}

/** The key, address or provider changed, so the last test no longer counts. */
function needsTest() {
  turn++;
  testPassed = false;
  testButton.disabled = false;
  testResult.textContent = "";
  saveResult.textContent = "";
  refresh();
}

$("switch").onclick = () => {
  provider = provider === "gemini" ? "other" : "gemini";
  consent.checked = false;
  const kept = provider === saved.settings.provider ? saved.settings.model : "";
  showModels(kept ? [kept] : [], kept);
  needsTest();
};
for (const field of [geminiKey, otherKey]) field.oninput = needsTest;
address.oninput = () => {
  consent.checked = false;
  needsTest();
};
consent.onchange = refresh;
model.onchange = needsTest;
$("get-key").onclick = () => void invoke("open_key_page");

testButton.onclick = async () => {
  const mine = ++turn;
  testPassed = false;
  testButton.disabled = true;
  testResult.textContent = "Testing…";
  refresh();
  let message = "It works.";
  try {
    const { models, chosen, problem } = await invoke<TestResult>("test_connection", { draft: draft() });
    if (mine !== turn) return;
    showModels(models, chosen);
    testPassed = problem === null;
    if (problem) message = problem.message;
  } catch (error) {
    if (mine !== turn) return;
    message = (error as UiError).message;
  }
  testButton.disabled = false;
  testResult.textContent = message;
  refresh();
};

hotkey.onkeydown = (event) => {
  // Tab, Enter and plain letters keep their normal meaning.
  if (!event.ctrlKey && !event.altKey) return;
  event.preventDefault();
  if (/^(Control|Alt|Shift|Meta)/.test(event.code)) return;
  hotkey.value = [
    event.ctrlKey && "Ctrl",
    event.altKey && "Alt",
    event.shiftKey && "Shift",
    event.code.replace(/^(Key|Digit)/, ""),
  ]
    .filter(Boolean)
    .join("+");
  saveResult.textContent = "";
};

$<HTMLFormElement>("form").onsubmit = async (event) => {
  event.preventDefault();
  if (saveButton.disabled) return;
  const { settings, new_key } = draft();
  const keptKey = provider === "gemini" ? saved.has_gemini_key : saved.has_other_key && sameProvider();
  saveButton.disabled = true;
  try {
    await invoke("save_settings", { draft: { settings, new_key } });
    const hasKey = new_key !== null || keptKey;
    saved = {
      settings,
      has_gemini_key: provider === "gemini" ? hasKey : saved.has_gemini_key,
      has_other_key: provider === "other" ? hasKey : saved.has_other_key,
      first_run: false,
      problem: null,
    };
    keyInput().value = "";
    saveResult.textContent = `Saved. Select text anywhere and press ${settings.hotkey}.`;
  } catch (error) {
    saveResult.textContent = (error as UiError).message;
  }
  refresh();
};

address.value = saved.settings.other_url;
hotkey.value = saved.settings.hotkey;
autostart.checked = saved.settings.start_with_windows;
showModels(saved.settings.model ? [saved.settings.model] : [], saved.settings.model);
refresh();
