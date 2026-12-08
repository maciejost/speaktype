import { useState } from "react";
import { SegmentedControl } from "@/components/ui";
import { useStore } from "@/lib/store";
import { useApplyTheme } from "@/lib/theme";
import { useTauriEvent } from "@/lib/useTauriEvent";
import { DictionaryScreen } from "@/screens/dictionary/DictionaryScreen";
import { HistoryScreen } from "@/screens/history/HistoryScreen";
import { OnboardingScreen } from "@/screens/onboarding/OnboardingScreen";
import { SettingsScreen } from "@/screens/settings/SettingsScreen";
import { NAV, type Route } from "./routes";

export function App() {
  const { settings } = useStore();
  const [route, setRoute] = useState<Route>("history");
  // The menu bar menu can open a specific screen.
  useTauriEvent<string>("navigate", ({ payload }) => {
    if (NAV.some((item) => item.value === payload)) setRoute(payload as Route);
  });
  useApplyTheme(settings.theme);

  if (!settings.hasCompletedOnboarding) {
    return <OnboardingScreen />;
  }

  return (
    <div className="flex h-full flex-col bg-app">
      {/* The window's traffic lights sit at the left of this bar. */}
      <header data-tauri-drag-region className="flex h-[52px] shrink-0 items-center pr-3 pl-[78px]">
        <SegmentedControl value={route} options={NAV} onChange={setRoute} className="w-full" />
      </header>
      <main key={route} className="min-h-0 flex-1 animate-fade-in">
        {route === "history" && <HistoryScreen />}
        {route === "dictionary" && <DictionaryScreen />}
        {route === "settings" && <SettingsScreen />}
      </main>
    </div>
  );
}
