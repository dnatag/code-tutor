export type Place = { path: string; line: number; end: number };

/** Reads `/full/path/file.rs:12`, `:12-20` or `#L12-L20`, also after `C:/`; null for anything that isn't a local file. */
export function placeOf(href: string): Place | null {
  let link = href.replace(/^file:\/\//, "");
  if (/^[a-z][a-z0-9+.-]+:(?!\d)/i.test(link) || link.startsWith("//") || link.startsWith("#")) return null;
  try {
    link = decodeURIComponent(link);
  } catch {
    // A stray % is part of the file name.
  }
  link = link.replace(/^\/(?=[a-z]:[\\/])/i, ""); // Windows: `/C:/x` is `C:/x`.
  const match = /^(.+?)(?:(?::|#L)(\d+)(?::\d+)?(?:-L?(\d+))?)?$/.exec(link);
  if (!match) return null; // The sanitizer took the address away.
  const line = Number(match[2] ?? 1);
  return { path: match[1]!, line, end: Math.max(line, Number(match[3] ?? line)) };
}
