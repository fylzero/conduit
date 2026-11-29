/**
 * Sizes the way Finder shows them (decimal units). Values of 100 or more
 * drop the decimal unless `decimals` asks for a fixed number of places.
 */
export function formatSize(bytes: number, decimals?: number): string {
  if (bytes < 1000) return `${bytes} bytes`;
  const units = ["KB", "MB", "GB", "TB"];
  let v = bytes;
  let i = -1;
  do {
    v /= 1000;
    i++;
  } while (v >= 1000 && i < units.length - 1);
  const places = decimals ?? (v >= 100 ? 0 : 1);
  return `${v.toFixed(places)} ${units[i]}`;
}

/** MTP dates look like "20261127T183436", sometimes with ".0", "Z" or an offset. */
export function parseMtpDate(s: string): Date | null {
  const m = /^(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})(\d{2})/.exec(s);
  if (!m) return null;
  const [, y, mo, d, h, mi, se] = m.map(Number);
  const rest = s.slice(15).replace(/^\.\d+/, "");
  if (rest === "Z") return new Date(Date.UTC(y, mo - 1, d, h, mi, se));
  const off = /^([+-])(\d{2})(\d{2})$/.exec(rest);
  if (off) {
    const mins = (Number(off[2]) * 60 + Number(off[3])) * (off[1] === "+" ? 1 : -1);
    return new Date(Date.UTC(y, mo - 1, d, h, mi, se) - mins * 60_000);
  }
  return new Date(y, mo - 1, d, h, mi, se); // device local time
}

const dateFmt = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

export function formatDate(s: string): string {
  const d = parseMtpDate(s);
  return d ? dateFmt.format(d) : "—";
}
