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
