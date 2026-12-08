import { useToast } from "@/components/ui";
import { errorMessage } from "@/lib/api";
import { useStore } from "@/lib/store";
import { HotkeyRecorder } from "./HotkeyRecorder";

/** Chooses the dictation hotkey by recording a shortcut. */
export function HotkeyPicker() {
  const { settings, updateSettings } = useStore();
  const toast = useToast();
  const save = (hotkey: string) => updateSettings({ hotkey }).catch((e) => toast(errorMessage(e), "error"));

  return <HotkeyRecorder value={settings.hotkey} onChange={save} />;
}
