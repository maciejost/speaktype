import { BookA, FileText, Settings, type LucideIcon } from "lucide-react";

export type Route = "history" | "dictionary" | "settings";

export const NAV: { route: Route; label: string; icon: LucideIcon }[] = [
  { route: "history", label: "History", icon: FileText },
  { route: "dictionary", label: "Dictionary", icon: BookA },
  { route: "settings", label: "Settings", icon: Settings },
];
