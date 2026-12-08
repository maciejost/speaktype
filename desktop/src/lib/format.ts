const KEY_NAMES: Record<string, string> = {
  Super: "⌘",
  Cmd: "⌘",
  Command: "⌘",
  Ctrl: "⌃",
  Control: "⌃",
  Alt: "⌥",
  Option: "⌥",
  Shift: "⇧",
  ArrowUp: "↑",
  ArrowDown: "↓",
  ArrowLeft: "←",
  ArrowRight: "→",
  Escape: "Esc",
  Backquote: "`",
  Minus: "-",
  Equal: "=",
  Comma: ",",
  Period: ".",
  Slash: "/",
  Semicolon: ";",
  Quote: "'",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
};

/** Single-modifier hotkeys, as stored in settings, and how they're shown. */
export const MODIFIER_HOTKEY_LABELS: Record<string, string> = {
  Fn: "fn",
  RightCommand: "Right ⌘",
  LeftCommand: "Left ⌘",
  RightOption: "Right ⌥",
  LeftOption: "Left ⌥",
  RightControl: "Right ⌃",
  LeftControl: "Left ⌃",
};

/** Splits "Ctrl+Shift+Space" into display labels for keycaps. */
export function hotkeyParts(hotkey: string): string[] {
  if (MODIFIER_HOTKEY_LABELS[hotkey]) return [MODIFIER_HOTKEY_LABELS[hotkey]];
  return hotkey
    .split("+")
    .filter(Boolean)
    .map((part) => KEY_NAMES[part] || part);
}

/** 75 → "1:15" */
export function formatClock(totalSeconds: number) {
  const s = Math.max(0, Math.floor(totalSeconds));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

/** 4500 → "1h 15m", 95 → "1m 35s", 12 → "12s" */
export function formatDuration(totalSeconds: number) {
  const s = Math.round(totalSeconds);
  if (s >= 3600) return `${Math.floor(s / 3600)}h ${Math.floor((s % 3600) / 60)}m`;
  if (s >= 60) return `${Math.floor(s / 60)}m ${s % 60}s`;
  return `${s}s`;
}

export function formatNumber(n: number) {
  return n.toLocaleString();
}

export function formatTime(ms: number) {
  return new Date(ms).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
}

/** "Today", "Yesterday", weekday within a week, else a date. */
export function formatDay(ms: number) {
  const date = new Date(ms);
  const today = new Date();
  const startOf = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const days = Math.round((startOf(today) - startOf(date)) / 86_400_000);
  if (days === 0) return "Today";
  if (days === 1) return "Yesterday";
  if (days < 7) return date.toLocaleDateString([], { weekday: "long" });
  return date.toLocaleDateString([], {
    month: "long",
    day: "numeric",
    year: date.getFullYear() === today.getFullYear() ? undefined : "numeric",
  });
}

export function startOfDay(ms: number) {
  const d = new Date(ms);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
}
