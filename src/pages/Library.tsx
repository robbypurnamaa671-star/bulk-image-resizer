import { useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Archive, Play, Trash2, X } from "lucide-react";
import { guard, refresh, removeItems, set, startProcessing, updateSettings, useStore } from "../lib/store";
import { bytes } from "../lib/utils";
import { Button, Checkbox, Input, Toggle } from "../components/ui";
import { AddButtons, ConfirmButton, EmptyDrop, PageHeader, StatusBadge } from "../components/common";
import { ImageList } from "../components/ImageList";
import { Thumb } from "../components/Thumb";
import { ExportDialog } from "../components/ExportDialog";

const cols = "grid grid-cols-[1rem_2.75rem_minmax(0,1fr)_7rem_4rem_5.5rem_9rem_2rem] items-center gap-3";

export function Library() {
  const s = useStore();
  const [query, setQuery] = useState("");
  const [exportIds, setExportIds] = useState<number[] | null>(null);
  const items = useMemo(() => {
    const q = query.trim().toLowerCase();
    return q ? s.items.filter((i) => `${i.relDir}/${i.name}`.toLowerCase().includes(q)) : s.items;
  }, [s.items, query]);

  const picked = [...s.selected];
  const shown = items.filter((i) => s.selected.has(i.id)).length;
  const all = shown === 0 ? false : shown === items.length ? true : "indeterminate";
  const toggle = (id: number) => {
    const next = new Set(s.selected);
    if (!next.delete(id)) next.add(id);
    set({ selected: next });
  };
  const busy = s.run.running;

  return (
    <>
      <PageHeader title="Image Library" subtitle={`${s.items.length.toLocaleString()} images`}>
        <AddButtons />
      </PageHeader>
      {s.items.length === 0 ? (
        <EmptyDrop />
      ) : (
        <>
          <div className="flex flex-wrap items-center gap-2">
            <Input aria-label="Search" placeholder="Search by name or folder" className="w-64" value={query} onChange={(e) => setQuery(e.target.value)} />
            <div className="w-48"><Toggle label="Include subfolders" checked={s.settings.recursive} onChange={(recursive) => updateSettings({ recursive })} /></div>
            <div className="flex-1" />
            {picked.length > 0 ? (
              <>
                <span className="text-sm text-muted-foreground">{picked.length} selected</span>
                <Button size="sm" disabled={busy} onClick={() => void startProcessing("all", picked)}><Play /> Process</Button>
                <Button size="sm" variant="outline" disabled={busy} onClick={() => setExportIds(picked)}><Archive /> Export</Button>
                <Button size="sm" variant="outline" disabled={busy} onClick={() => void removeItems(picked)}><Trash2 /> Remove</Button>
              </>
            ) : (
              <ConfirmButton disabled={busy} onConfirm={() => void guard(invoke("clear_library")).then(refresh)}>
                <Trash2 /> Clear library
              </ConfirmButton>
            )}
          </div>
          <ImageList
            items={items}
            header={
              <div className={cols}>
                <Checkbox
                  aria-label="Select all"
                  checked={all}
                  onCheckedChange={(v) => {
                    const next = new Set(s.selected);
                    items.forEach((i) => (v ? next.add(i.id) : next.delete(i.id)));
                    set({ selected: next });
                  }}
                />
                <span /><span>Name</span><span>Dimensions</span><span>Format</span><span>Size</span><span>Status</span><span />
              </div>
            }
            row={(item) => (
              <div className={`${cols} h-full`}>
                <Checkbox aria-label={`Select ${item.name}`} checked={s.selected.has(item.id)} onCheckedChange={() => toggle(item.id)} />
                <Thumb id={item.id} broken={!!item.error} />
                <div className="min-w-0">
                  <p className="truncate font-medium" title={item.path}>{item.name}</p>
                  <p className="truncate text-xs text-muted-foreground">{item.relDir}</p>
                </div>
                <span className="tabular-nums">{item.width ? `${item.width} × ${item.height}` : "–"}</span>
                <span className="uppercase">{item.format}</span>
                <span className="tabular-nums">{bytes(item.size)}</span>
                <div><StatusBadge item={item} result={s.results.get(item.id)} active={s.active.has(item.id)} stale={s.results.get(item.id)?.signature !== s.signature} /></div>
                <Button size="icon" variant="ghost" aria-label={`Remove ${item.name}`} disabled={busy} onClick={() => void removeItems([item.id])}><X /></Button>
              </div>
            )}
          />
        </>
      )}
      <ExportDialog open={exportIds !== null} ids={exportIds} onClose={() => setExportIds(null)} />
    </>
  );
}
