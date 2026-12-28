import { useEffect, useState } from "react";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { ImageOff } from "lucide-react";

// Newest requests first, a few at a time, and nothing for rows already scrolled away.
const cache = new Map<number, string | null>();
let queue: { id: number; wanted: () => boolean; done: (url: string | null) => void }[] = [];
let busy = 0;

function pump() {
  while (busy < 3 && queue.length) {
    const job = queue.pop()!;
    if (!job.wanted()) continue;
    busy++;
    invoke<string>("get_thumbnail", { id: job.id })
      .then((path) => convertFileSrc(path))
      .catch(() => null)
      .then((url) => {
        cache.set(job.id, url);
        job.done(url);
        busy--;
        pump();
      });
  }
}

export function Thumb({ id, broken }: { id: number; broken?: boolean }) {
  const [url, setUrl] = useState<string | null | undefined>(cache.get(id));
  useEffect(() => {
    if (broken) return;
    if (cache.has(id)) return setUrl(cache.get(id));
    setUrl(undefined);
    let alive = true;
    queue.push({ id, wanted: () => alive, done: (u) => alive && setUrl(u) });
    pump();
    return () => {
      alive = false;
    };
  }, [id, broken]);
  return (
    <div className="flex size-11 shrink-0 items-center justify-center overflow-hidden rounded-md bg-muted">
      {broken || url === null ? (
        <ImageOff className="size-4 text-muted-foreground" />
      ) : url ? (
        <img src={url} alt="" className="max-h-full max-w-full" draggable={false} />
      ) : null}
    </div>
  );
}
