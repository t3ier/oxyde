// Graphiques générés en SVG (insérés tels quels dans le rapport).

export interface Datum {
  label: string;
  count: number;
}

// Palette des graphiques : uniquement des couleurs de la DA (charte PDF-3) — anthracite, orange, info,
// atone, texte 2, puis des teintes claires de ces jetons (orange, info, anthracite éclaircis)
const PALETTE = ['#2B2F36', '#F18F07', '#1C6D9E', '#71787F', '#555B63', '#F7BC6A', '#6DB3E0', '#C3C8CE'];
/** Couleurs d'état (charte PDF-2) : mêmes valeurs que rapport.typ ; le vert du papier garde #1F8A4C (l'interface est passée à #1A7741 pour le contraste, COU-7). */
const STATE_COLORS = { succes: '#1F8A4C', alerte: '#B45309', erreur: '#C0392B' } as const;
const SEMANTIC: Record<string, string> = {
  satisfaisant: STATE_COLORS.succes,
  acceptable: STATE_COLORS.alerte,
  obsolète: STATE_COLORS.erreur,
  critique: STATE_COLORS.erreur,
  moyenne: STATE_COLORS.alerte,
  faible: STATE_COLORS.succes,
};
const FONT = "font-family=\"Segoe UI, Arial, sans-serif\"";

const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
const clip = (s: string, n: number) => (s.length > n ? `${s.slice(0, n - 1)}…` : s);

function colors(data: Datum[]): string[] {
  let i = 0;
  return data.map((d) => SEMANTIC[d.label.toLowerCase()] ?? PALETTE[i++ % PALETTE.length]);
}

/** Compte les occurrences d'une liste de valeurs, de la plus fréquente à la plus rare. */
export function countValues(values: string[], maxSlices = 7): Datum[] {
  const map = new Map<string, number>();
  for (const raw of values) {
    const v = raw.trim() || 'Non renseigné';
    map.set(v, (map.get(v) ?? 0) + 1);
  }
  const sorted = [...map.entries()].map(([label, count]) => ({ label, count })).sort((a, b) => b.count - a.count);
  if (sorted.length <= maxSlices) return sorted;
  const head = sorted.slice(0, maxSlices - 1);
  const rest = sorted.slice(maxSlices - 1).reduce((s, d) => s + d.count, 0);
  return [...head, { label: 'Autres', count: rest }];
}

export function donutSvg(data: Datum[]): string {
  const total = data.reduce((s, d) => s + d.count, 0);
  const cols = colors(data);
  const cx = 120;
  const cy = 120;
  const r = 96;
  const ri = 58;
  const rowH = 26;
  const H = Math.max(240, 40 + data.length * rowH);
  const yOff = (H - 240) / 2;
  let angle = -Math.PI / 2;
  const parts: string[] = [];
  const pt = (rad: number, a: number) => `${(cx + rad * Math.cos(a)).toFixed(2)} ${(cy + yOff + rad * Math.sin(a)).toFixed(2)}`;
  data.forEach((d, i) => {
    const frac = d.count / total;
    if (frac >= 0.9999) {
      parts.push(`<circle cx="${cx}" cy="${cy + yOff}" r="${(r + ri) / 2}" fill="none" stroke="${cols[i]}" stroke-width="${r - ri}"/>`);
      return;
    }
    const a0 = angle;
    const a1 = angle + frac * Math.PI * 2;
    angle = a1;
    const large = a1 - a0 > Math.PI ? 1 : 0;
    parts.push(
      `<path d="M ${pt(r, a0)} A ${r} ${r} 0 ${large} 1 ${pt(r, a1)} L ${pt(ri, a1)} A ${ri} ${ri} 0 ${large} 0 ${pt(ri, a0)} Z" fill="${cols[i]}" stroke="#ffffff" stroke-width="2"/>`,
    );
  });
  const ly = (H - data.length * rowH) / 2;
  const legend = data
    .map((d, i) => {
      const y = ly + i * rowH;
      const pct = Math.round((d.count / total) * 100);
      return `<rect x="252" y="${y + 4}" width="13" height="13" rx="3" fill="${cols[i]}"/><text x="274" y="${y + 15}" ${FONT} font-size="13" fill="#2B2F36">${esc(clip(d.label, 26))}</text><text x="508" y="${y + 15}" ${FONT} font-size="13" fill="#71787F" text-anchor="end">${d.count} (${pct} %)</text>`;
    })
    .join('');
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 520 ${H}" width="520" height="${H}">${parts.join('')}<text x="${cx}" y="${cy + yOff + 2}" ${FONT} font-size="30" font-weight="bold" fill="#2B2F36" text-anchor="middle">${total}</text><text x="${cx}" y="${cy + yOff + 22}" ${FONT} font-size="12" fill="#71787F" text-anchor="middle">au total</text>${legend}</svg>`;
}

/** Anneau compact, légende dessous : prévu pour deux graphiques côte à côte. */
export function donutCompactSvg(data: Datum[]): string {
  const total = data.reduce((s, d) => s + d.count, 0);
  const cols = colors(data);
  const W = 260;
  const cx = W / 2;
  const cy = 84;
  const r = 74;
  const ri = 46;
  const rowH = 21;
  const H = 178 + data.length * rowH;
  let angle = -Math.PI / 2;
  const pt = (rad: number, a: number) => `${(cx + rad * Math.cos(a)).toFixed(2)} ${(cy + rad * Math.sin(a)).toFixed(2)}`;
  const parts = data.map((d, i) => {
    const frac = d.count / total;
    if (frac >= 0.9999) return `<circle cx="${cx}" cy="${cy}" r="${(r + ri) / 2}" fill="none" stroke="${cols[i]}" stroke-width="${r - ri}"/>`;
    const a0 = angle;
    const a1 = angle + frac * Math.PI * 2;
    angle = a1;
    const large = a1 - a0 > Math.PI ? 1 : 0;
    return `<path d="M ${pt(r, a0)} A ${r} ${r} 0 ${large} 1 ${pt(r, a1)} L ${pt(ri, a1)} A ${ri} ${ri} 0 ${large} 0 ${pt(ri, a0)} Z" fill="${cols[i]}" stroke="#ffffff" stroke-width="2"/>`;
  });
  const legend = data
    .map((d, i) => {
      const y = 176 + i * rowH;
      const pct = Math.round((d.count / total) * 100);
      return `<rect x="14" y="${y}" width="11" height="11" rx="2.5" fill="${cols[i]}"/><text x="33" y="${y + 10}" ${FONT} font-size="11.5" fill="#2B2F36">${esc(clip(d.label, 22))}</text><text x="${W - 14}" y="${y + 10}" ${FONT} font-size="11.5" fill="#71787F" text-anchor="end">${d.count} (${pct} %)</text>`;
    })
    .join('');
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${W} ${H}" width="${W}" height="${H}">${parts.join('')}<text x="${cx}" y="${cy + 3}" ${FONT} font-size="26" font-weight="bold" fill="#2B2F36" text-anchor="middle">${total}</text><text x="${cx}" y="${cy + 19}" ${FONT} font-size="10.5" fill="#71787F" text-anchor="middle">au total</text>${legend}</svg>`;
}

interface Score {
  label: string;
  score: number; // 0 à 100
}

/** Couleur d'une note : les seuils du tableau et de la synthèse (`level-of` de rapport.typ) : 80 % et plus, 50 à 79 %, moins de 50 %. */
const scoreColor = (s: number) => (s >= 80 ? STATE_COLORS.succes : s >= 50 ? STATE_COLORS.alerte : STATE_COLORS.erreur);

/** Radar des notes par domaine (au moins trois domaines). */
export function radarSvg(scores: Score[]): string {
  const n = scores.length;
  const W = 460;
  const H = 330;
  const cx = W / 2;
  const cy = H / 2 + 4;
  const R = 104;
  const at = (i: number, ratio: number) => {
    const a = -Math.PI / 2 + (i * 2 * Math.PI) / n;
    return [cx + R * ratio * Math.cos(a), cy + R * ratio * Math.sin(a)] as const;
  };
  const ring = (ratio: number) => scores.map((_, i) => at(i, ratio).map((v) => v.toFixed(1)).join(',')).join(' ');
  const rings = [0.25, 0.5, 0.75, 1].map((r) => `<polygon points="${ring(r)}" fill="none" stroke="#E4E7EC" stroke-width="${r === 1 ? 1.2 : 0.7}"/>`).join('');
  const axes = scores.map((_, i) => { const [x, y] = at(i, 1); return `<line x1="${cx}" y1="${cy}" x2="${x.toFixed(1)}" y2="${y.toFixed(1)}" stroke="#E4E7EC" stroke-width="0.7"/>`; }).join('');
  const shape = scores.map((s, i) => at(i, Math.max(0.04, s.score / 100)).map((v) => v.toFixed(1)).join(',')).join(' ');
  const dots = scores.map((s, i) => { const [x, y] = at(i, Math.max(0.04, s.score / 100)); return `<circle cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="3.6" fill="${scoreColor(s.score)}" stroke="#ffffff" stroke-width="1.2"/>`; }).join('');
  const labels = scores
    .map((s, i) => {
      const [x, y] = at(i, 1.16);
      const anchor = Math.abs(x - cx) < 12 ? 'middle' : x > cx ? 'start' : 'end';
      const dy = y < cy - R * 0.9 ? -8 : y > cy + R * 0.9 ? 10 : 0;
      return `<text x="${x.toFixed(1)}" y="${(y + dy).toFixed(1)}" ${FONT} font-size="11.5" fill="#2B2F36" text-anchor="${anchor}">${esc(clip(s.label, 24))}</text><text x="${x.toFixed(1)}" y="${(y + dy + 14).toFixed(1)}" ${FONT} font-size="11" font-weight="bold" fill="${scoreColor(s.score)}" text-anchor="${anchor}">${s.score} %</text>`;
    })
    .join('');
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${W} ${H}" width="${W}" height="${H}">${rings}${axes}<polygon points="${shape}" fill="#2B2F36" fill-opacity="0.16" stroke="#2B2F36" stroke-width="2" stroke-linejoin="round"/>${dots}${labels}</svg>`;
}

/** Notes par domaine en barres (repli quand il y a moins de trois domaines évalués). */
export function scoreBarsSvg(scores: Score[]): string {
  const rowH = 30;
  const H = scores.length * rowH + 12;
  const x0 = 190;
  const wMax = 230;
  const rows = scores
    .map((s, i) => {
      const y = 6 + i * rowH;
      return `<text x="${x0 - 10}" y="${y + 17}" ${FONT} font-size="12.5" fill="#2B2F36" text-anchor="end">${esc(clip(s.label, 26))}</text><rect x="${x0}" y="${y + 4}" width="${wMax}" height="18" rx="3" fill="#F2F4F7"/><rect x="${x0}" y="${y + 4}" width="${Math.max(3, (s.score / 100) * wMax).toFixed(1)}" height="18" rx="3" fill="${scoreColor(s.score)}"/><text x="${x0 + wMax + 8}" y="${y + 17}" ${FONT} font-size="12.5" font-weight="bold" fill="#2B2F36">${s.score} %</text>`;
    })
    .join('');
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 480 ${H}" width="480" height="${H}">${rows}</svg>`;
}

export function barsSvg(data: Datum[]): string {
  const max = Math.max(...data.map((d) => d.count), 1);
  const cols = colors(data);
  const rowH = 30;
  const H = data.length * rowH + 12;
  const x0 = 170;
  const wMax = 290;
  const rows = data
    .map((d, i) => {
      const y = 6 + i * rowH;
      const w = Math.max(3, (d.count / max) * wMax);
      return `<text x="${x0 - 10}" y="${y + 17}" ${FONT} font-size="13" fill="#2B2F36" text-anchor="end">${esc(clip(d.label, 22))}</text><rect x="${x0}" y="${y + 3}" width="${w.toFixed(1)}" height="20" rx="3" fill="${cols[i]}"/><text x="${(x0 + w + 8).toFixed(1)}" y="${y + 17}" ${FONT} font-size="13" font-weight="bold" fill="#2B2F36">${d.count}</text>`;
    })
    .join('');
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 520 ${H}" width="520" height="${H}"><line x1="${x0}" y1="2" x2="${x0}" y2="${H - 2}" stroke="#E4E7EC" stroke-width="1"/>${rows}</svg>`;
}
