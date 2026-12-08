import { BookA, FileText, Settings } from "lucide-react";
import type { Segment } from "@/components/ui";

export type Route = "history" | "dictionary" | "settings";

export const NAV: Segment<Route>[] = [
  { value: "history", label: "Historikk", icon: FileText },
  { value: "dictionary", label: "Ordbok", icon: BookA },
  { value: "settings", label: "Innstillinger", icon: Settings },
];
