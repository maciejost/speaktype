import { Hotkey, Select, useToast, type SelectOption } from "@/components/ui";
import { errorMessage } from "@/lib/api";
import { MODIFIER_HOTKEY_LABELS } from "@/lib/format";
import { useStore } from "@/lib/store";
import { HotkeyRecorder } from "./HotkeyRecorder";

const CUSTOM = "custom";

/**
 * Chooses the dictation hotkey: a single modifier key (Fn…), or any shortcut
 * the user records. Single modifier keys need Accessibility; without it a
 * regular shortcut is used in their place.
 */
export function HotkeyPicker() {
  const { settings, status, activeHotkey, updateSettings } = useStore();
  const toast = useToast();
  const save = (hotkey: string) => updateSettings({ hotkey }).catch((e) => toast(errorMessage(e), "error"));

  const modifiers = status.modifierHotkeys;
  const isModifier = modifiers.includes(settings.hotkey);
  const fallingBack = isModifier && activeHotkey !== settings.hotkey;

  const options: SelectOption<string>[] = [
    ...modifiers.map((key) => ({
      value: key,
      label: MODIFIER_HOTKEY_LABELS[key] === "fn" ? "fn-tasten (Globe)" : `${MODIFIER_HOTKEY_LABELS[key]}-tasten`,
      detail: !status.canSimulateInput ? "Krever tilgjengelighet" : key === "Fn" ? "Anbefalt" : undefined,
    })),
    { value: CUSTOM, label: "Egen hurtigtast…" },
  ];

  return (
    <div className="flex w-full flex-col gap-2">
      <div className="flex flex-wrap items-center gap-2">
        <Select
          value={isModifier ? settings.hotkey : CUSTOM}
          options={options}
          onChange={(value) => {
            // Keep the current custom shortcut until the user records a new one.
            if (value !== CUSTOM) save(value);
            else if (isModifier) save("Ctrl+Shift+Space");
          }}
          aria-label="Hurtigtast"
          className="min-w-[180px] flex-1"
        />
        {!isModifier && <HotkeyRecorder value={settings.hotkey} onChange={save} />}
      </div>
      {fallingBack && (
        <p className="flex flex-wrap items-center gap-1.5 type-caption text-ink-muted">
          Bruker <Hotkey value={activeHotkey} /> til tilgjengelighet er tillatt
        </p>
      )}
    </div>
  );
}
