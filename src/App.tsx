import { useEffect } from "react";
import { History as HistoryIcon, Images, LayoutDashboard, ListChecks, Scaling, Settings as SettingsIcon, X } from "lucide-react";
import { dismissToast, set, useStore, type Page } from "./lib/store";
import { cn } from "./lib/utils";
import { Progress } from "./components/ui";
import { Dashboard } from "./pages/Dashboard";
import { Library } from "./pages/Library";
import { ResizeSettings } from "./pages/ResizeSettings";
import { Queue } from "./pages/Queue";
import { History } from "./pages/History";
import { SettingsPage } from "./pages/SettingsPage";

const nav: [Page, string, typeof Images, () => React.ReactNode][] = [
  ["dashboard", "Dashboard", LayoutDashboard, Dashboard],
  ["library", "Image Library", Images, Library],
  ["resize", "Resize Settings", Scaling, ResizeSettings],
  ["queue", "Processing Queue", ListChecks, Queue],
  ["history", "Export History", HistoryIcon, History],
  ["settings", "Settings", SettingsIcon, SettingsPage],
];

export function App() {
  const s = useStore();
  const theme = s.settings?.theme ?? "system";
  useEffect(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => document.documentElement.classList.toggle("dark", theme === "dark" || (theme === "system" && media.matches));
    apply();
    media.addEventListener("change", apply);
    return () => media.removeEventListener("change", apply);
  }, [theme]);

  if (!s.ready) return <p className="p-8 text-muted-foreground">Loading…</p>;
  const Current = nav.find((n) => n[0] === s.page)![3];
  const finished = s.run.done + s.run.failed + s.run.skipped + s.run.cancelledFiles;

  return (
    <div className="flex h-full" onContextMenu={(e) => e.preventDefault()}>
      <aside className="flex w-56 shrink-0 flex-col gap-1 border-r border-border bg-card p-3">
        <div className="mb-3 px-2 pt-1">
          <p className="font-semibold leading-tight">Bulk Image Resizer</p>
          <p className="text-xs text-muted-foreground">& Optimizer · offline</p>
        </div>
        <nav className="flex flex-col gap-1">
          {nav.map(([page, label, Icon]) => (
            <button
              key={page}
              aria-current={s.page === page ? "page" : undefined}
              onClick={() => set({ page })}
              className={cn("flex cursor-pointer items-center gap-3 rounded-md px-3 py-2 text-left font-medium text-muted-foreground hover:bg-muted", s.page === page && "bg-primary/10 text-primary hover:bg-primary/10")}
            >
              <Icon className="size-4" /> {label}
              {page === "queue" && s.interrupted && <span className="ml-auto size-2 rounded-full bg-warning" />}
            </button>
          ))}
        </nav>
        <div className="mt-auto space-y-3 px-2 text-xs text-muted-foreground">
          {s.importing && (
            <div className="space-y-1">
              <p>Importing {s.importing[1] ? `${s.importing[0]} / ${s.importing[1]}` : "…"}</p>
              <Progress value={s.importing[1] ? (100 * s.importing[0]) / s.importing[1] : 0} />
            </div>
          )}
          {s.run.running && (
            <div className="space-y-1">
              <p>{s.run.paused ? "Paused" : "Processing"} {finished} / {s.run.total}</p>
              <Progress value={(100 * finished) / s.run.total} />
            </div>
          )}
        </div>
      </aside>
      <main className="flex min-w-0 flex-1 flex-col gap-4 overflow-auto p-5">
        <Current />
      </main>

      {s.dragging && (
        <div className="pointer-events-none fixed inset-3 z-50 flex items-center justify-center rounded-2xl border-4 border-dashed border-primary bg-background/85 text-xl font-semibold">
          Drop to add images
        </div>
      )}
      <div className="fixed right-4 bottom-4 z-50 flex w-96 flex-col gap-2" aria-live="polite">
        {s.toasts.map((t) => (
          <div key={t.id} className={cn("flex items-start gap-2 rounded-lg border border-border bg-card p-3 text-sm shadow-lg", t.error && "border-danger/60 text-danger")}>
            <p className="min-w-0 flex-1 break-words">{t.text}</p>
            <button aria-label="Dismiss" className="cursor-pointer" onClick={() => dismissToast(t.id)}><X className="size-4" /></button>
          </div>
        ))}
      </div>
    </div>
  );
}
