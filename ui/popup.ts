import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Action, PopupState, Rewrite, Style, UiError } from "./types";

const NAMES: Record<Style, string> = {
  fixed: "Fixed",
  professional: "Professional",
  casual: "Casual",
  social: "Social",
  polite: "Polite",
};

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const popup = $("popup");
const choices: [HTMLButtonElement, Action][] = [
  [$("fix"), "fix_grammar"],
  [$("style"), "writing_style"],
];
const loading = $("loading");
const errorBox = $("error");
const errorText = $("error-text");
const errorButton = $<HTMLButtonElement>("error-button");
const results = $("results");

let session = 0;
let lastAction: Action | null = null;
/** Counts requests and sessions, so a late answer can tell it is out of date. */
let turn = 0;

const fit = () => invoke("fit_popup", { height: popup.offsetHeight });

function showError(error: UiError | null) {
  errorBox.hidden = !error;
  errorText.textContent = error?.message ?? "";
  errorButton.hidden = !error || error.action === "none";
  errorButton.textContent = error?.action === "settings" ? "Open Settings" : "Try again";
  errorButton.onclick = () => {
    if (error?.action === "settings") void invoke("open_settings");
    else if (lastAction) void rewrite(lastAction);
  };
}

function showResults(rewrites: Rewrite[]) {
  results.replaceChildren(...rewrites.map(card));
  results.hidden = rewrites.length === 0;
}

function button(label: string, className: string) {
  const element = document.createElement("button");
  element.type = "button";
  element.className = className;
  element.textContent = label;
  return element;
}

function card({ style, text }: Rewrite) {
  const item = document.createElement("li");
  const name = document.createElement("h2");
  name.textContent = NAMES[style];
  const body = document.createElement("p");
  body.textContent = text;

  const copy = button("Copy", "quiet");
  copy.setAttribute("aria-label", `Copy ${NAMES[style]}`);
  copy.onclick = () =>
    attempt("copy_result", style, () => {
      copy.textContent = "Copied";
    });
  const replace = button("Replace", "primary");
  replace.setAttribute("aria-label", `Replace with ${NAMES[style]}`);
  replace.onclick = async () => {
    const buttons = [...results.querySelectorAll("button")];
    for (const b of buttons) b.disabled = true;
    await attempt("replace_with", style);
    for (const b of buttons) b.disabled = false;
  };

  const actions = document.createElement("div");
  actions.className = "actions";
  actions.append(copy, replace);
  item.append(name, body, actions);
  return item;
}

async function attempt(command: string, style: Style, done?: () => void) {
  const mine = turn;
  try {
    await invoke(command, { session, style });
    done?.();
  } catch (error) {
    if (mine !== turn) return;
    showError(error as UiError);
    await fit();
  }
}

async function rewrite(action: Action) {
  const mine = ++turn;
  lastAction = action;
  for (const [element, its] of choices) element.setAttribute("aria-pressed", `${its === action}`);
  showError(null);
  showResults([]);
  loading.hidden = false;
  await fit();
  let rewrites: Rewrite[] = [];
  let error: UiError | null = null;
  try {
    rewrites = await invoke<Rewrite[]>("rewrite", { session, action });
  } catch (reason) {
    error = reason as UiError;
  }
  if (mine !== turn) return;
  loading.hidden = true;
  showError(error);
  showResults(rewrites);
  await fit();
}

async function newSession() {
  const mine = ++turn;
  const state = await invoke<PopupState>("popup_state");
  if (mine !== turn) return;
  session = state.session;
  lastAction = null;
  loading.hidden = true;
  showResults([]);
  showError(state.error);
  for (const [element] of choices) {
    element.hidden = state.error !== null;
    element.setAttribute("aria-pressed", "false");
  }
  await fit();
  (state.error ? $("close") : choices[0]![0]).focus();
}

for (const [element, action] of choices) element.onclick = () => void rewrite(action);
$("close").onclick = () => void invoke("close_popup");
document.onkeydown = (event) => {
  if (event.key === "Escape" && !event.repeat) void invoke("close_popup");
  // Holding Enter or Space must not press a button again and again.
  if (event.repeat && (event.key === "Enter" || event.key === " ")) event.preventDefault();
};

await listen("new-session", newSession);
await newSession();
