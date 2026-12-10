import {
  ChefHat,
  Command,
  Ear,
  Globe,
  Hand,
  Keyboard,
  Mic,
  Monitor,
  Moon,
  PanelBottom,
  Plus,
  RotateCw,
  Shield,
  Sun,
  SquareTerminal,
  Volume2,
  type LucideIcon,
} from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { ExtraHotkeyPicker } from "@/components/settings/ExtraHotkeyPicker";
import { HotkeyPicker } from "@/components/settings/HotkeyPicker";
import { PermissionList } from "@/components/PermissionList";
import {
  Badge,
  Button,
  Card,
  EmptyState,
  Page,
  Section,
  SegmentedControl,
  Select,
  SettingRow,
  Switch,
  useToast,
  type SelectOption,
} from "@/components/ui";
import { api, errorMessage, type InputDevice, type Settings } from "@/lib/api";
import { cn } from "@/lib/cn";
import { herdrLabel, useHerdrStatus } from "@/lib/hooks";
import { LANGUAGES } from "@/lib/languages";
import { useStore } from "@/lib/store";

type Tab = "general" | "audio" | "permissions";

const TABS: { value: Tab; label: string; icon: LucideIcon }[] = [
  { value: "general", label: "Generelt", icon: Command },
  { value: "audio", label: "Lyd", icon: Mic },
  { value: "permissions", label: "Tilganger", icon: Shield },
];

export function SettingsScreen() {
  const [tab, setTab] = useState<Tab>("general");

  return (
    <Page>
      <SegmentedControl value={tab} options={TABS} onChange={setTab} className="mb-5 w-full" />
      {tab === "general" && <GeneralTab />}
      {tab === "audio" && <AudioTab />}
      {tab === "permissions" && <PermissionsTab />}
    </Page>
  );
}

/** Saves a settings change and shows a toast if the backend rejects it. */
function useSave() {
  const { updateSettings } = useStore();
  const toast = useToast();
  return useCallback(
    (patch: Partial<Settings>) => updateSettings(patch).catch((e) => toast(errorMessage(e), "error")),
    [updateSettings, toast],
  );
}

function GeneralTab() {
  const { settings } = useStore();
  const save = useSave();

  return (
    <>
      <Section title="Utseende">
        <SettingRow icon={Sun} tone="neutral" label="Tema" description="Følg systemet, eller velg selv." stacked>
          <SegmentedControl
            value={settings.theme}
            onChange={(theme) => save({ theme })}
            options={[
              { value: "system", label: "System", icon: Monitor },
              { value: "light", label: "Lyst", icon: Sun },
              { value: "dark", label: "Mørkt", icon: Moon },
            ]}
            className="w-full"
          />
        </SettingRow>
      </Section>

      <Section title="Hurtigtaster">
        <SettingRow
          icon={Keyboard}
          tone="neutral"
          label="Hurtigtast for diktering"
          description="Virker i alle apper. Teksten kopieres, så du limer inn med ⌘V."
          stacked
        >
          <HotkeyPicker />
        </SettingRow>
        <SettingRow
          icon={Plus}
          tone="neutral"
          label="Ekstra hurtigtast"
          description="Valgfri. Virker likt, for eksempel en ledig tast som F18 på et eksternt tastatur."
          stacked
        >
          <ExtraHotkeyPicker />
        </SettingRow>
        <SettingRow
          icon={Hand}
          tone="neutral"
          label="Opptaksmodus"
          stacked
          description={
            settings.recordingMode === "hold"
              ? "Hold inne hurtigtasten mens du snakker, og slipp når du er ferdig."
              : "Trykk hurtigtasten for å starte opptaket, og trykk igjen for å stoppe."
          }
        >
          <SegmentedControl
            value={settings.recordingMode}
            onChange={(recordingMode) => save({ recordingMode })}
            options={[
              { value: "hold", label: "Hold inne" },
              { value: "toggle", label: "Av/på" },
            ]}
            className="w-full"
          />
        </SettingRow>
      </Section>

      <Section title="Oppførsel">
        <SettingRow
          icon={Command}
          tone="neutral"
          label="Vis ikon i menylinjen"
          description="Rask tilgang til diktering og vinduet."
        >
          <Switch checked={settings.showTrayIcon} onChange={(showTrayIcon) => save({ showTrayIcon })} />
        </SettingRow>
        <SettingRow
          icon={SquareTerminal}
          tone="neutral"
          label="Send til herdr"
          description={
            settings.sendToHerdr
              ? "Når en terminal er fremst og herdr kjører, skrives teksten rett i panen som har fokus."
              : "Teksten kopieres som ellers, også i herdr."
          }
        >
          <div className="flex items-center gap-2.5">
            <HerdrBadge />
            <Switch checked={settings.sendToHerdr} onChange={(sendToHerdr) => save({ sendToHerdr })} />
          </div>
        </SettingRow>
        <SettingRow
          icon={PanelBottom}
          tone="neutral"
          label="Vis alltid opptakspillen"
          description={
            settings.alwaysShowPill
              ? "Den lille opptakeren blir på skjermen også når du ikke dikterer."
              : "Opptakeren vises mens du dikterer, og skjules når du er ferdig."
          }
        >
          <Switch checked={settings.alwaysShowPill} onChange={(alwaysShowPill) => save({ alwaysShowPill })} />
        </SettingRow>
      </Section>

      <KitchenSection />
      <LanguageSection />
    </>
  );
}

/** Whether herdr answers right now. */
function HerdrBadge() {
  const status = useHerdrStatus();
  if (!status) return null;
  return <Badge tone={status.connected ? "success" : "neutral"}>{herdrLabel(status)}</Badge>;
}

const AUTOMATIC_VOICE = "";

function KitchenSection() {
  const { settings } = useStore();
  const save = useSave();
  const herdr = useHerdrStatus();
  const [voices, setVoices] = useState<string[]>([]);
  useEffect(() => {
    api.listVoices().then(setVoices, () => setVoices([]));
  }, []);
  const options: SelectOption<string>[] = [
    { value: AUTOMATIC_VOICE, label: "Automatisk", detail: "Beste norske stemme" },
    ...voices.map((voice) => ({ value: voice, label: voice })),
  ];

  return (
    <Section title="Kjøkkenmodus">
      <SettingRow
        icon={ChefHat}
        tone="neutral"
        label="Kjøkkenmodus"
        description={
          settings.kitchenMode && herdr && !herdr.connected
            ? "På, men herdr svarer ikke. Start herdr, så sendes dikteringen til Claude."
            : settings.kitchenMode
            ? "Dikteringen sendes til Claude i herdr, og svaret leses opp. Si «stopp», «gjenta», «avbryt» eller «bytt til …»."
            : "Snakk med Claude i herdr uten å se på skjermen. Kan også slås på fra menylinjen."
        }
      >
        <Switch checked={settings.kitchenMode} onChange={(kitchenMode) => save({ kitchenMode })} />
      </SettingRow>
      <SettingRow
        icon={Ear}
        tone="neutral"
        label="Lytt etter «Claude»"
        description={
          settings.wakeWord
            ? "I kjøkkenmodus lytter BM Speak hele tiden og reagerer på alt som starter med «Claude, …»."
            : "Uten hurtigtast: start det du sier med «Claude, …». Mikrofonen står på i kjøkkenmodus."
        }
      >
        <Switch
          checked={settings.wakeWord}
          disabled={!settings.kitchenMode}
          onChange={(wakeWord) => save({ wakeWord })}
        />
      </SettingRow>
      <SettingRow
        icon={Volume2}
        tone="neutral"
        label="Stemme"
        description="Last ned en bedre norsk stemme i Systeminnstillinger: søk etter «Opplest innhold»."
        stacked
      >
        <div className="flex w-full items-center gap-2">
          <Select
            value={settings.voice}
            options={options}
            onChange={(voice) => save({ voice })}
            aria-label="Stemme"
            className="min-w-0 flex-1"
          />
          <Button onClick={() => api.previewVoice(settings.voice)}>Prøv</Button>
        </div>
      </SettingRow>
    </Section>
  );
}

function LanguageSection() {
  const { settings } = useStore();
  const save = useSave();
  const options: SelectOption<string>[] = LANGUAGES.map(([code, name]) => ({ value: code, label: name }));

  return (
    <Section title="Språk">
      <SettingRow
        icon={Globe}
        tone="neutral"
        label="Språket du snakker"
        description="Gjenkjenning velger norsk eller engelsk for hver diktering. Velg ett språk for å hoppe over gjenkjenningen."
        stacked
      >
        <Select
          value={settings.language}
          options={options}
          onChange={(language) => save({ language })}
          aria-label="Språk"
          className="w-full"
        />
      </SettingRow>
    </Section>
  );
}

function AudioTab() {
  const { settings } = useStore();
  const save = useSave();
  const [devices, setDevices] = useState<InputDevice[]>();
  const [refreshing, setRefreshing] = useState(false);

  const refresh = useCallback(async () => {
    setRefreshing(true);
    setDevices(await api.listInputDevices());
    setRefreshing(false);
  }, []);

  useEffect(() => {
    refresh();
  }, [refresh]);

  const selectedExists = devices?.some((d) => d.id === settings.inputDevice);
  const rows = [
    { id: "", name: "Systemstandard", detail: devices?.find((d) => d.isDefault)?.name },
    ...(devices ?? []).map((d) => ({ id: d.id, name: d.name, detail: undefined })),
  ];

  return (
    <>
      <div className="mb-3 flex items-end px-1">
        <div className="flex-1">
          <h2 className="type-section">Mikrofon</h2>
          <p className="mt-0.5 type-small text-ink-secondary">BM Speak tar opp fra denne.</p>
        </div>
        <Button size="sm" variant="ghost" icon={RotateCw} loading={refreshing} onClick={refresh}>
          Oppdater
        </Button>
      </div>

      {devices && devices.length === 0 ? (
        <Card>
          <EmptyState icon={Mic} title="Fant ingen mikrofoner" description="Koble til en mikrofon og trykk Oppdater." />
        </Card>
      ) : (
        <div className="flex flex-col gap-2">
          {rows.map((row) => {
            const selected = row.id === settings.inputDevice || (row.id === "" && !selectedExists);
            return (
              <button
                key={row.id || "default"}
                type="button"
                onClick={() => save({ inputDevice: row.id })}
                className={cn(
                  "flex items-center gap-3.5 rounded-card border bg-surface px-4 py-3.5 text-left transition-colors",
                  selected ? "border-accent/50" : "border-line hover:border-line-strong",
                )}
              >
                <span
                  className={cn(
                    "flex size-[18px] shrink-0 items-center justify-center rounded-full border-[1.5px] transition-colors",
                    selected ? "border-accent" : "border-line-strong",
                  )}
                >
                  {selected && <span className="size-2 rounded-full bg-accent" />}
                </span>
                <span className="min-w-0 flex-1">
                  <span className="block truncate type-label">{row.name}</span>
                  {row.detail && <span className="block truncate type-caption text-ink-muted">{row.detail}</span>}
                </span>
                {selected && (
                  <Badge tone="success" icon={Mic}>
                    I bruk
                  </Badge>
                )}
              </button>
            );
          })}
        </div>
      )}
    </>
  );
}

function PermissionsTab() {
  return (
    <>
      <div className="mb-3 px-1">
        <h2 className="type-section">Tilganger</h2>
        <p className="mt-0.5 type-small text-ink-secondary">
          Mikrofonen er den eneste tilgangen BM Speak trenger.
        </p>
      </div>
      <PermissionList />
    </>
  );
}
