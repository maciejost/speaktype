import { ArrowLeft, ArrowRight, Feather, Lock, Zap, type LucideIcon } from "lucide-react";
import { useState, type ReactNode } from "react";
import { LogoMark } from "@/components/brand/LogoMark";
import { PillPreview } from "@/components/brand/PillPreview";
import { HotkeyPicker } from "@/components/settings/HotkeyPicker";
import { PermissionList } from "@/components/PermissionList";
import { Button, Card, IconTile } from "@/components/ui";
import { cn } from "@/lib/cn";
import { useStore } from "@/lib/store";

type Step = "welcome" | "permissions" | "ready";
const STEPS: Step[] = ["welcome", "permissions", "ready"];

export function OnboardingScreen() {
  const { updateSettings } = useStore();
  const [index, setIndex] = useState(0);
  const step = STEPS[index];
  const back = () => setIndex((i) => Math.max(0, i - 1));
  const next = () => setIndex((i) => Math.min(STEPS.length - 1, i + 1));
  const finish = () => updateSettings({ hasCompletedOnboarding: true });

  return (
    <div className="relative flex h-full flex-col bg-app">
      <div className="pointer-events-none absolute inset-x-0 top-0 h-[70%] bg-glow" />

      <header data-tauri-drag-region className="relative flex h-14 shrink-0 items-center justify-center">
        <div className="pointer-events-none flex items-center gap-2">
          <LogoMark className="size-6" />
          <span className="type-label">BM Speak</span>
        </div>
      </header>

      <div key={step} className="relative flex flex-1 animate-fade-in flex-col items-center overflow-y-auto px-5">
        <div className="my-auto w-full py-6">
          {step === "welcome" && <Welcome />}
          {step === "permissions" && <Permissions />}
          {step === "ready" && <Ready />}
        </div>
      </div>

      <footer className="relative flex shrink-0 items-center px-5 pt-3 pb-5">
        <div className="flex-1">
          {index > 0 && (
            <Button variant="ghost" icon={ArrowLeft} onClick={back}>
              Tilbake
            </Button>
          )}
        </div>
        <div className="flex gap-1.5">
          {STEPS.map((s, i) => (
            <span
              key={s}
              className={cn(
                "h-1.5 rounded-full transition-all duration-300 ease-out-soft",
                i === index ? "w-6 bg-primary" : "w-1.5 bg-line-strong",
              )}
            />
          ))}
        </div>
        <div className="flex flex-1 justify-end">
          {step === "ready" ? (
            <Button variant="accent" onClick={finish}>
              Start
              <ArrowRight size={16} />
            </Button>
          ) : (
            <Button variant="accent" onClick={next}>
              {step === "welcome" ? "Kom i gang" : "Fortsett"}
              <ArrowRight size={16} />
            </Button>
          )}
        </div>
      </footer>
    </div>
  );
}

function StepHeader({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className="text-center">
      <h1 className="type-display">{title}</h1>
      {children && <p className="mx-auto mt-3 type-body text-ink-secondary">{children}</p>}
    </div>
  );
}

function Welcome() {
  const features: { icon: LucideIcon; title: string; description: string }[] = [
    { icon: Lock, title: "Privat", description: "Stemmen din forlater aldri maskinen." },
    { icon: Zap, title: "Rask", description: "Tale blir til tekst på omtrent et sekund." },
    { icon: Feather, title: "Lett", description: "Tar lite plass og sparer batteriet." },
  ];
  return (
    <div className="flex flex-col items-center">
      <PillPreview className="mb-8" />
      <StepHeader title="Velkommen til BM Speak!">
        Hold inne en tast, snakk som vanlig, og lim inn teksten med ⌘V. I herdr havner den rett i panen.
      </StepHeader>
      <div className="mt-8 flex w-full flex-col gap-2">
        {features.map(({ icon, title, description }) => (
          <Card key={title} padding="sm" className="flex items-center gap-3.5">
            <IconTile icon={icon} tone="brand" />
            <div>
              <h3 className="type-label">{title}</h3>
              <p className="type-small text-ink-secondary">{description}</p>
            </div>
          </Card>
        ))}
      </div>
    </div>
  );
}

function Permissions() {
  return (
    <>
      <StepHeader title="Gi tilgang">
        BM Speak lytter bare mens du dikterer. Mikrofonen er den eneste tilgangen appen trenger.
      </StepHeader>
      <div className="mt-8">
        <PermissionList />
      </div>
    </>
  );
}

function Ready() {
  const { settings } = useStore();
  return (
    <>
      <StepHeader title="Velg hurtigtast">
        {settings.recordingMode === "hold" ? "Hold inne" : "Trykk på"} tasten og snakk. Teksten kopieres, så du limer
        inn med ⌘V.
      </StepHeader>
      <Card className="mt-8 flex flex-col items-center gap-4 py-6">
        <HotkeyPicker />
        <p className="type-small text-ink-muted">Du kan endre dette senere under Innstillinger.</p>
      </Card>
    </>
  );
}
