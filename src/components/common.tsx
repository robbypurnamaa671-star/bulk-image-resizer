import { useEffect, useState } from "react";
import { FolderPlus, ImagePlus, Upload } from "lucide-react";
import type { FileResult, Item } from "../lib/types";
import { pickFiles, pickFolder, updateSettings, useStore } from "../lib/store";
import { Badge, Button, Toggle } from "./ui";

export function PageHeader({ title, subtitle, children }: { title: string; subtitle?: string; children?: React.ReactNode }) {
  return (
    <header className="flex flex-wrap items-center justify-between gap-3">
      <div>
        <h1 className="text-xl font-semibold tracking-tight">{title}</h1>
        {subtitle && <p className="text-sm text-muted-foreground">{subtitle}</p>}
      </div>
      <div className="flex flex-wrap items-center gap-2">{children}</div>
    </header>
  );
}

export function AddButtons() {
  const { importing } = useStore();
  return (
    <>
      <Button variant="outline" onClick={() => void pickFolder()} disabled={!!importing}>
        <FolderPlus /> Add folder
      </Button>
      <Button onClick={() => void pickFiles()} disabled={!!importing}>
        <ImagePlus /> Add images
      </Button>
    </>
  );
}

export function EmptyDrop() {
  const { settings } = useStore();
  return (
    <div className="flex flex-1 flex-col items-center justify-center gap-4 rounded-xl border-2 border-dashed border-border p-10 text-center">
      <Upload className="size-10 text-primary" />
      <div>
        <p className="text-base font-semibold">Drop images or folders here</p>
        <p className="text-sm text-muted-foreground">JPG, PNG, WEBP, BMP and TIFF. Everything is processed on this computer.</p>
      </div>
      <div className="flex gap-2"><AddButtons /></div>
      <div className="w-64 text-left">
        <Toggle label="Include subfolders" checked={settings.recursive} onChange={(recursive) => updateSettings({ recursive })} />
      </div>
    </div>
  );
}

export function StatusBadge({ item, result, active, stale }: { item: Item; result?: FileResult; active: boolean; stale: boolean }) {
  if (active) return <Badge tone="primary">Processing</Badge>;
  if (!result) {
    return item.error ? <Badge tone="danger" title={item.error}>Unreadable</Badge> : <Badge>Pending</Badge>;
  }
  if (result.status === "done") {
    return stale
      ? <Badge tone="warning" title="Settings changed after this file was processed">Done · old settings</Badge>
      : <Badge tone="success">Done</Badge>;
  }
  const map = { failed: ["danger", "Failed"], skipped: ["warning", "Skipped"], cancelled: ["neutral", "Cancelled"], pending: ["neutral", "Pending"], processing: ["primary", "Processing"] } as const;
  const [tone, label] = map[result.status];
  return <Badge tone={tone} title={result.error ?? undefined}>{label}</Badge>;
}

/** A destructive button that needs a second click. */
export function ConfirmButton({ children, onConfirm, disabled }: { children: React.ReactNode; onConfirm: () => void; disabled?: boolean }) {
  const [armed, setArmed] = useState(false);
  useEffect(() => {
    if (!armed) return;
    const t = setTimeout(() => setArmed(false), 3000);
    return () => clearTimeout(t);
  }, [armed]);
  return (
    <Button
      variant="danger"
      disabled={disabled}
      onClick={() => {
        if (armed) onConfirm();
        setArmed(!armed);
      }}
    >
      {armed ? "Click again to confirm" : children}
    </Button>
  );
}
