import { useRef } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import type { Item } from "../lib/types";

/** Only the visible rows exist in the DOM, so 10,000 images stay fast. */
export function ImageList(props: { items: Item[]; header: React.ReactNode; row: (item: Item) => React.ReactNode }) {
  const parent = useRef<HTMLDivElement>(null);
  const virtual = useVirtualizer({
    count: props.items.length,
    getScrollElement: () => parent.current,
    estimateSize: () => 60,
    overscan: 6,
    getItemKey: (i) => props.items[i].id,
  });
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-xl border border-border bg-card">
      <div className="border-b border-border bg-muted/50 px-4 py-2 text-xs font-semibold text-muted-foreground">{props.header}</div>
      <div ref={parent} className="min-h-0 flex-1 overflow-auto">
        <div className="relative w-full" style={{ height: virtual.getTotalSize() }}>
          {virtual.getVirtualItems().map((v) => (
            <div key={v.key} className="absolute left-0 w-full border-b border-border/60 px-4" style={{ height: v.size, transform: `translateY(${v.start}px)` }}>
              {props.row(props.items[v.index])}
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
