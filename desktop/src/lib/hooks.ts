import { useCallback, useEffect, useState } from "react";
import {
  api,
  type HerdrStatus,
  type HistoryItem,
  type Permission,
} from "./api";
import { useTauriEvent } from "./useTauriEvent";

/** History items, kept fresh as dictations finish. */
export function useHistory() {
  const [items, setItems] = useState<HistoryItem[]>();
  const refresh = useCallback(async () => setItems(await api.getHistory()), []);

  useEffect(() => {
    refresh();
  }, [refresh]);
  useTauriEvent("history-changed", () => refresh());

  return { items, refresh };
}

/** Whether herdr answers, kept fresh by the backend's checks. Undefined until known. */
export function useHerdrStatus() {
  const [status, setStatus] = useState<HerdrStatus>();
  useEffect(() => {
    api.getHerdrStatus().then(setStatus, () => {});
  }, []);
  useTauriEvent<HerdrStatus>("herdr-status", ({ payload }) => setStatus(payload));
  return status;
}

/** "Tilkoblet · 2 agenter" or "Ikke tilkoblet". */
export function herdrLabel(status: HerdrStatus) {
  if (!status.connected) return "Ikke tilkoblet";
  return `Tilkoblet · ${status.agents} ${status.agents === 1 ? "agent" : "agenter"}`;
}

/** Permission state, re-checked every second while mounted since users grant it in System Settings. */
export function usePermissions() {
  const [permissions, setPermissions] = useState<Permission[]>();
  useEffect(() => {
    let alive = true;
    const check = () => api.getPermissions().then((p) => alive && setPermissions(p));
    check();
    const timer = setInterval(check, 1000);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  }, []);
  return permissions;
}

/** Re-renders every `intervalMs` so relative times and live durations stay current. */
export function useNow(intervalMs = 1000, enabled = true) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    if (!enabled) return;
    const timer = setInterval(() => setNow(Date.now()), intervalMs);
    return () => clearInterval(timer);
  }, [intervalMs, enabled]);
  return now;
}

/** Copies text and reports success for a moment, for "Copied" button states. */
export function useCopy(resetMs = 1500) {
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const copy = useCallback(
    async (text: string, key = "default") => {
      await navigator.clipboard.writeText(text);
      setCopiedKey(key);
      setTimeout(() => setCopiedKey((k) => (k === key ? null : k)), resetMs);
    },
    [resetMs],
  );
  return { copy, copiedKey };
}
