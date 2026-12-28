import { useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Archive, Pause, Play, RotateCcw, Square } from "lucide-react";
import { guard, refresh, set, startProcessing, useStore } from "../lib/store";
import { bytes, savings } from "../lib/utils";
import { Button, Card, Progress, Select } from "../components/ui";
import { PageHeader, StatusBadge } from "../components/common";
import { ImageList } from "../components/ImageList";
import { Thumb } from "../components/Thumb";
import { ExportDialog } from "../components/ExportDialog";

const cols = "grid grid-cols-[2.75rem_minmax(0,1fr)_7rem_10rem_9rem] items-center gap-3";
type Filter = "all" | "done" | "problems" | "warnings" | "pending";

export function Queue() {
  const s = useStore();
  const [filter, setFilter] = useState<Filter>("all");
  const [exporting, setExporting] = useState(false);
  const run = s.run;
  const items = useMemo(
    () =>
      s.items.filter((i) => {
        const r = s.results.get(i.id);
        if (filter === "done") return r?.status === "done";
        if (filter === "problems") return r?.status === "failed" || r?.status === "skipped";
        if (filter === "warnings") return !!r?.warnings.length;
        if (filter === "pending") return !r || r.status === "cancelled";
        return true;
      }),
    [s.items, s.results, filter],
  );
  const finished = run.done + run.failed + run.skipped + run.cancelledFiles;
  const problems = [...s.results.values()].filter((r) => r.status === "failed" || r.status === "skipped").length;
  const done = [...s.results.values()].filter((r) => r.status === "done").length;
  const pause = async (paused: boolean) => {
    await guard(invoke("set_paused", { paused }));
    set({ run: { ...run, paused } });
  };

  return (
    <>
      <PageHeader title="Processing Queue">
        {run.running ? (
          <>
            {run.paused
              ? <Button onClick={() => void pause(false)}><Play /> Resume</Button>
              : <Button variant="outline" onClick={() => void pause(true)}><Pause /> Pause</Button>}
            <Button variant="danger" onClick={() => void guard(invoke("cancel_processing"))}><Square /> Cancel</Button>
          </>
        ) : (
          <>
            <Button disabled={!s.items.length} onClick={() => void startProcessing("remaining")}><Play /> Process remaining</Button>
            <Button variant="outline" disabled={!s.items.length} onClick={() => void startProcessing("all")}>Reprocess all</Button>
            <Button variant="outline" disabled={!problems} onClick={() => void startProcessing("failed")}><RotateCcw /> Retry failed</Button>
            <Button variant="outline" disabled={!done} onClick={() => setExporting(true)}><Archive /> Export ZIP</Button>
          </>
        )}
      </PageHeader>

      {s.interrupted && (
        <Card className="flex items-center justify-between gap-4 border-warning/50">
          <p className="text-sm">The last batch was interrupted. Finished images were kept.</p>
          <div className="flex gap-2">
            <Button size="sm" onClick={() => void startProcessing("remaining")}>Resume batch</Button>
            <Button size="sm" variant="ghost" onClick={() => void guard(invoke("dismiss_interrupted")).then(refresh)}>Dismiss</Button>
          </div>
        </Card>
      )}

      <Card className="space-y-2 p-4">
        <Progress value={run.total ? (100 * finished) / run.total : 0} />
        <div className="flex flex-wrap justify-between gap-2 text-sm text-muted-foreground tabular-nums">
          <span>
            {run.total ? `${finished} of ${run.total}` : "No batch run yet in this session"}
            {run.running && (run.paused ? " · paused" : " · processing")}
          </span>
          <span>
            {run.done} done · {run.failed} failed · {run.skipped} skipped
            {run.cancelledFiles > 0 && ` · ${run.cancelledFiles} cancelled`}
            {run.total > 0 && ` · ${(run.elapsedMs / 1000).toFixed(1)} s`}
          </span>
        </div>
      </Card>

      <Select<Filter> label="Filter" className="w-48" value={filter} onChange={setFilter} options={[["all", "All images"], ["done", "Done"], ["problems", "Failed or skipped"], ["warnings", "With warnings"], ["pending", "Pending"]]} />
      <ImageList
        items={items}
        header={<div className={cols}><span /><span>File</span><span>Output</span><span>Size</span><span>Status</span></div>}
        row={(item) => {
          const r = s.results.get(item.id);
          const note = r?.error ?? r?.warnings[0] ?? item.error;
          return (
            <div className={`${cols} h-full`}>
              <Thumb id={item.id} broken={!!item.error} />
              <div className="min-w-0">
                <p className="truncate font-medium" title={item.path}>{item.name}</p>
                <p className={`truncate text-xs ${r?.error || item.error ? "text-danger" : "text-warning"}`} title={[note, ...(r?.warnings.slice(1) ?? [])].filter(Boolean).join("\n")}>{note}</p>
              </div>
              <span className="tabular-nums">{r?.status === "done" ? `${r.outWidth} × ${r.outHeight}` : "–"}</span>
              <div className="tabular-nums">
                {r?.status === "done" ? (
                  <>
                    <p>{bytes(r.outSize)}</p>
                    <p className="text-xs text-muted-foreground">{r.copied && r.outSize === item.size ? "copied unchanged" : savings(item.size, r.outSize)}</p>
                  </>
                ) : "–"}
              </div>
              <div><StatusBadge item={item} result={r} active={s.active.has(item.id)} stale={r?.signature !== s.signature} /></div>
            </div>
          );
        }}
      />
      <ExportDialog open={exporting} ids={null} onClose={() => setExporting(false)} />
    </>
  );
}
