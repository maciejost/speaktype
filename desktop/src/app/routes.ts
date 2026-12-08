import { BookA, Cpu, FileText, Settings, type LucideIcon } from "lucide-react";

export type Route = "history" | "dictionary" | "models" | "settings";

export const NAV: { route: Route; label: string; icon: LucideIcon }[] = [
  { route: "history", label: "History", icon: FileText },
  { route: "dictionary", label: "Dictionary", icon: BookA },
  { route: "models", label: "AI Models", icon: Cpu },
  { route: "settings", label: "Settings", icon: Settings },
];
