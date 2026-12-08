import { X } from "lucide-react";
import { IconButton, useToast } from "@/components/ui";
import { errorMessage } from "@/lib/api";
import { useStore } from "@/lib/store";
import { HotkeyRecorder } from "./HotkeyRecorder";

/** A second shortcut next to the hotkey, e.g. a spare key on an external keyboard. */
export function ExtraHotkeyPicker() {
  const { settings, updateSettings } = useStore();
  const toast = useToast();
  const save = (extraHotkey: string) => updateSettings({ extraHotkey }).catch((e) => toast(errorMessage(e), "error"));

  return (
    <div className="flex w-full items-center gap-2">
      <HotkeyRecorder
        value={settings.extraHotkey}
        onChange={save}
        placeholder="Ingen – klikk og trykk en tast"
      />
      {settings.extraHotkey && <IconButton icon={X} label="Fjern ekstra hurtigtast" onClick={() => save("")} />}
    </div>
  );
}
