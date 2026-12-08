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

      <div key={step} className="relative flex flex-1 animate-fade-in flex-col items-center overflow-y-auto px-10">
        <div className="my-auto w-full max-w-[600px] py-8">
          {step === "welcome" && <Welcome />}
          {step === "permissions" && <Permissions />}
          {step === "ready" && <Ready />}
        </div>
      </div>

      <footer className="relative flex shrink-0 items-center px-8 pt-4 pb-7">
        <div className="flex-1">
          {index > 0 && (
            <Button variant="ghost" icon={ArrowLeft} onClick={back}>
              Back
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
            <Button variant="accent" size="lg" onClick={finish}>
              Start dictating
              <ArrowRight size={16} />
            </Button>
          ) : (
            <Button
              variant="accent"
              size="lg"
              onClick={next}
            >
              {step === "welcome" ? "Get started" : "Continue"}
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
      {children && <p className="mx-auto mt-3 max-w-[460px] type-body-lg text-ink-secondary">{children}</p>}
    </div>
  );
}

function Welcome() {
  const features: { icon: LucideIcon; title: string; description: string }[] = [
    { icon: Lock, title: "Private", description: "Your voice never leaves this computer." },
    { icon: Zap, title: "Fast", description: "Speech becomes text in about a second." },
    { icon: Feather, title: "Lightweight", description: "Tiny footprint, easy on your battery." },
  ];
  return (
    <div className="flex flex-col items-center">
      <PillPreview className="mb-10" />
      <StepHeader title="Welcome to BM Speak!">
        Hold a key, speak naturally, and your words appear in whatever app you're using.
      </StepHeader>
      <div className="mt-12 grid w-full grid-cols-3 gap-3">
        {features.map(({ icon, title, description }) => (
          <Card key={title} interactive padding="lg" className="flex flex-col items-center text-center">
            <IconTile icon={icon} tone="brand" size="md" />
            <h3 className="mt-4 type-section">{title}</h3>
            <p className="mt-1.5 type-body text-ink-secondary">{description}</p>
          </Card>
        ))}
      </div>
    </div>
  );
}

function Permissions() {
  return (
    <>
      <StepHeader title="Allow access">
        BM Speak only listens while you dictate. Accessibility lets it paste for you; without it, press ⌘V yourself.
      </StepHeader>
      <div className="mt-10">
        <PermissionList />
      </div>
    </>
  );
}

function Ready() {
  const { settings } = useStore();
  return (
    <>
      <StepHeader title="Pick your hotkey">
        Click into any text field, {settings.recordingMode === "hold" ? "hold" : "press"} it and speak.
      </StepHeader>
      <Card className="mt-10 flex flex-col items-center gap-4 py-8">
        <HotkeyPicker />
        <p className="type-small text-ink-muted">You can change this later in Settings.</p>
      </Card>
    </>
  );
}
