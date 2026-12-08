import { useEffect, useState } from "react";
import { useStore } from "@/lib/store";
import { useTauriEvent } from "@/lib/useTauriEvent";
import { NAV } from "./routes";
import { useApplyTheme } from "@/lib/theme";
import { DashboardScreen } from "@/screens/dashboard/DashboardScreen";
import { DictionaryScreen } from "@/screens/dictionary/DictionaryScreen";
import { HistoryScreen } from "@/screens/history/HistoryScreen";
import { ModelsScreen } from "@/screens/models/ModelsScreen";
import { OnboardingScreen } from "@/screens/onboarding/OnboardingScreen";
import { SettingsScreen } from "@/screens/settings/SettingsScreen";
import { StatisticsScreen } from "@/screens/statistics/StatisticsScreen";
import type { Route } from "./routes";
import { Sidebar } from "./Sidebar";

export function App() {
  const { settings, models, updateSettings } = useStore();
  const [route, setRoute] = useState<Route>("dashboard");
  // The menu bar panel can open a specific screen.
  useTauriEvent<string>("navigate", ({ payload }) => {
    if (NAV.some((item) => item.route === payload)) setRoute(payload as Route);
  });
  useApplyTheme(settings.theme);

  // First launch without a model: start on AI Models, once.
  useEffect(() => {
    if (!settings.hasShownModelPrompt && !models.some((m) => m.downloaded) && models.length > 0) {
      setRoute("models");
      updateSettings({ hasShownModelPrompt: true });
    }
  }, [settings.hasShownModelPrompt, models, updateSettings]);

  if (!settings.hasCompletedOnboarding) {
    return <OnboardingScreen />;
  }

  return (
    <div className="flex h-full">
      <Sidebar route={route} onNavigate={setRoute} />
      <main key={route} className="h-full min-w-0 flex-1 animate-fade-in bg-app">
        {route === "dashboard" && <DashboardScreen onNavigate={setRoute} />}
        {route === "history" && <HistoryScreen />}
        {route === "dictionary" && <DictionaryScreen />}
        {route === "statistics" && <StatisticsScreen />}
        {route === "models" && <ModelsScreen />}
        {route === "settings" && <SettingsScreen />}
      </main>
    </div>
  );
}
