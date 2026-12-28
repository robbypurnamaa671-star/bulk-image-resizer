import { invoke } from "@tauri-apps/api/core";
import { Archive, Play } from "lucide-react";
import { useState } from "react";
import { guard, set, startProcessing, useStore } from "../lib/store";
import { bytes, savings } from "../lib/utils";
import { Button, Card, Progress } from "../components/ui";
import { AddButtons, EmptyDrop, PageHeader } from "../components/common";
import { ExportDialog } from "../components/ExportDialog";

export function Dashboard() {
  const s = useStore();
  const [exporting, setExporting] = useState(false);
  let done = 0, failed = 0, total = 0, processedBefore = 0, after = 0;
  for (const item of s.items) {
    total += item.size;
    const r = s.results.get(item.id);
    if (r?.status === "done") {
      done++;
      processedBefore += item.size;
      after += r.outSize;
    } else if (r?.status === "failed" || r?.status === "skipped" || (!r && item.error)) failed++;
  }
  const stats: [string, string, string?][] = [
    ["Images uploaded", s.items.length.toLocaleString()],
    ["Processed", done.toLocaleString()],
    ["Failed or skipped", failed.toLocaleString()],
    ["Original size", bytes(total)],
    ["Output size", bytes(after), done ? `${bytes(processedBefore)} processed so far` : undefined],
    ["Storage saved", done ? savings(processedBefore, after) : "–"],
  ];
  const last = s.history[0];
  return (
    <>
      <PageHeader title="Dashboard" subtitle="Resize, optimize and bundle images without leaving this computer.">
        <AddButtons />
      </PageHeader>
      <div className="grid grid-cols-3 gap-3">
        {stats.map(([label, value, hint]) => (
          <Card key={label} className="p-4">
            <p className="text-xs font-medium text-muted-foreground">{label}</p>
            <p className="mt-1 text-2xl font-semibold tabular-nums">{value}</p>
            {hint && <p className="text-xs text-muted-foreground">{hint}</p>}
          </Card>
        ))}
      </div>
      {s.items.length === 0 ? (
        <EmptyDrop />
      ) : (
        <Card className="space-y-3">
          <h2 className="font-semibold">Current batch</h2>
          <Progress value={(100 * done) / s.items.length} />
          <p className="text-sm text-muted-foreground">{done} of {s.items.length} processed</p>
          <div className="flex gap-2">
            <Button disabled={s.run.running} onClick={() => void startProcessing("remaining")}><Play /> Process images</Button>
            <Button variant="outline" disabled={!done || s.run.running} onClick={() => setExporting(true)}><Archive /> Export ZIP</Button>
            <Button variant="ghost" onClick={() => set({ page: "resize" })}>Review resize settings</Button>
          </div>
        </Card>
      )}
      {last && (
        <Card className="flex items-center justify-between gap-4">
          <div className="min-w-0">
            <p className="text-xs font-medium text-muted-foreground">Last export</p>
            <p className="truncate text-sm" title={last.zipPath}>{last.zipPath}</p>
          </div>
          <Button variant="outline" size="sm" onClick={() => void guard(invoke("reveal", { path: last.zipPath }))}>Show in folder</Button>
        </Card>
      )}
      <ExportDialog open={exporting} ids={null} onClose={() => setExporting(false)} />
    </>
  );
}
