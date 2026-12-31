// These mirror the Rust types the app sends to its pages.

export type Action = "fix_grammar" | "writing_style";
export type Style = "fixed" | "professional" | "casual" | "social" | "polite";

export interface Rewrite {
  style: Style;
  text: string;
}

export interface UiError {
  message: string;
  action: "retry" | "settings" | "none";
}

export interface PopupState {
  session: number;
  error: UiError | null;
}

export interface Settings {
  hotkey: string;
  provider: "gemini" | "other";
  model: string;
  other_url: string;
  start_with_windows: boolean;
}

export interface SettingsView {
  settings: Settings;
  has_gemini_key: boolean;
  has_other_key: boolean;
  first_run: boolean;
  problem: UiError | null;
}

export interface Draft {
  settings: Settings;
  new_key: string | null;
}

export interface TestResult {
  models: string[];
  chosen: string;
  problem: UiError | null;
}
