import { useEffect, useState } from "react";
import { File, Image } from "lucide-react";
import { api, type HistoryItem } from "./api";
import { useMessages } from "./i18n";
import { readRuns, type Run } from "./richText";

function Highlight({ text, query }: { text: string; query: string }) {
  const position = query
    ? text.toLocaleLowerCase().indexOf(query.toLocaleLowerCase())
    : -1;
  if (position < 0) return <>{text}</>;
  return (
    <>
      {text.slice(0, position)}
      <mark>{text.slice(position, position + query.length)}</mark>
      {text.slice(position + query.length)}
    </>
  );
}

function Thumbnail({ id }: { id: number }) {
  const [source, setSource] = useState<string | null>(null);
  useEffect(() => {
    let cancelled = false;
    // The label next to it still identifies the item if this fails.
    api.thumbnail(id).then(
      (url) => !cancelled && setSource(url),
      () => {},
    );
    return () => {
      cancelled = true;
    };
  }, [id]);
  return source ? (
    <img className="thumbnail" src={source} alt="" />
  ) : (
    <Image size={16} />
  );
}

function RichText({ id, fallback }: { id: number; fallback: React.ReactNode }) {
  const [runs, setRuns] = useState<Run[]>([]);
  useEffect(() => {
    let cancelled = false;
    // The plain text stays visible if this fails.
    api.html(id).then(
      (html) => !cancelled && setRuns(html ? readRuns(html) : []),
      () => {},
    );
    return () => {
      cancelled = true;
    };
  }, [id]);
  if (runs.length === 0) return fallback;
  return runs.map((run, index) => (
    <span key={index} style={run.style}>
      {run.text}
    </span>
  ));
}

export default function ItemContent(props: {
  item: HistoryItem;
  query?: string;
}) {
  const { item, query = "" } = props;
  const t = useMessages();
  let label = item.preview.trim().replace(/\s+/g, " ");
  if (item.kind === "image") label = t.image(item.preview);
  if (item.kind === "files")
    label = item.preview.split("\n").join(t.listSeparator);
  const text = <Highlight text={label} query={query} />;
  if (item.kind === "text")
    return (
      <span className="row-text">
        {/* While searching, showing the match matters more than the formatting. */}
        {item.rich && !query ? (
          <RichText key={item.updatedAt} id={item.id} fallback={text} />
        ) : (
          text
        )}
      </span>
    );
  return (
    <span className="item-media">
      {item.kind === "image" ? <Thumbnail id={item.id} /> : <File size={16} />}
      <span>{text}</span>
    </span>
  );
}
