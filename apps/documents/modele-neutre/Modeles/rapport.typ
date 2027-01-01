// Modèle neutre de « Documents techniques ». Un modèle importé le remplace entièrement.
#let d = json("data.json")
#let accent = rgb("#3b55e6")
#let encre = rgb("#1a1d24")
#let gris = rgb("#646973")
#let filet = rgb("#d3d8e2")
#let doux = rgb("#f5f6f8")

#let txt(s) = str(if s == none { "" } else { s })
#let liste(v) = if v == none { () } else { v }

#set document(title: txt(d.title))
#set text(font: ("Segoe UI", "DejaVu Sans Mono"), size: 10pt, fill: encre, lang: "fr")
#set par(justify: false, leading: 0.65em)
#set page(paper: "a4", margin: (x: 2.2cm, top: 2.4cm, bottom: 2cm),
  header: context if here().page() > 1 {
    set text(size: 8pt, fill: gris)
    grid(columns: (1fr, auto), txt(d.title), txt(d.client.name))
    v(-6pt)
    line(length: 100%, stroke: 0.5pt + filet)
  },
  footer: context if here().page() > 1 { align(center, text(size: 8pt, fill: gris, counter(page).display("1 / 1", both: true))) })
#set heading(numbering: "1.1")
#show heading: it => block(above: 1.4em, below: 0.8em, sticky: true, text(fill: if it.level == 1 { accent } else { encre }, it))
#show link: set text(fill: accent)

// ---- Texte riche de l'éditeur ------------------------------------------------
#let ligne(nodes) = {
  for n in liste(nodes) {
    if n.type == "hardBreak" { linebreak() } else if n.type == "text" {
      let c = [#n.text]
      for m in liste(n.at("marks", default: ())) {
        if m.type == "bold" { c = strong(c) }
        else if m.type == "italic" { c = emph(c) }
        else if m.type == "underline" { c = underline(c) }
        else if m.type == "strike" { c = strike(c) }
        else if m.type == "code" { c = raw(n.text) }
        else if m.type == "link" { c = link(m.attrs.href, c) }
      }
      c
    }
  }
}
#let noeud(n) = {
  let fils = liste(n.at("content", default: ()))
  if n.type == "paragraph" { par(ligne(fils)) }
  else if n.type == "heading" { block(sticky: true, text(weight: "bold", size: 11pt, ligne(fils))) }
  else if n.type == "bulletList" { list(..fils.map(i => for c in liste(i.at("content", default: ())) { noeud(c) })) }
  else if n.type == "orderedList" { enum(..fils.map(i => for c in liste(i.at("content", default: ())) { noeud(c) })) }
  else if n.type == "blockquote" { pad(left: 10pt, for c in fils { noeud(c) }) }
  else if n.type == "codeBlock" { block(fill: doux, inset: 8pt, width: 100%, raw(fils.map(c => c.at("text", default: "")).join(""), block: true)) }
  else { for c in fils { noeud(c) } }
}
#let riche(doc) = if type(doc) == dictionary { for n in liste(doc.at("content", default: ())) { noeud(n) } }

// ---- Blocs -------------------------------------------------------------------
#let tableau(entetes, lignes) = if entetes.len() > 0 {
  table(columns: (auto,) * (entetes.len() - 1) + (1fr,), stroke: 0.5pt + filet, inset: 6pt,
    fill: (_, y) => if y == 0 { doux },
    table.header(..entetes.map(h => strong(txt(h)))),
    ..lignes.map(l => l.map(c => [#txt(c)])).flatten())
}
#let legende(c) = if c != none and c != "" { align(center, text(size: 8.5pt, fill: gris, txt(c))) }
#let encadre(couleur, corps) = block(width: 100%, inset: (x: 10pt, y: 8pt), stroke: (left: 3pt + couleur), fill: doux, corps)
#let couleurs = (warning: rgb("#c0392b"), positive: rgb("#1a7741"), info: rgb("#1c6d9e"), measures: accent)

#let bloc(b) = {
  if b.type == "text" { riche(b.doc) }
  else if b.type == "callout" { encadre(couleurs.at(b.kind, default: accent), riche(b.doc)) }
  else if b.type == "pagebreak" { pagebreak(weak: true) }
  else if b.type == "images" {
    grid(columns: (1fr,) * b.columns, gutter: 8pt, ..b.items.map(i => [
      #align(center, layout(t => { let l = if b.columns == 1 { b.at("width", default: 100) * 1% } else { 100% }; let p = image(i.file, width: t.width * l); if measure(p).height > 20cm { image(i.file, height: 20cm) } else { p } }))
      #legende(i.at("caption", default: none))
    ]))
  }
  else if b.type == "table" { tableau(b.headers, b.rows); legende(b.caption) }
  else if b.type == "chart" { align(center, image(b.file, width: b.at("width", default: 70) * 1%)); legende(b.caption) }
  else if b.type == "chartrow" { grid(columns: (1fr,) * b.items.len(), gutter: 10pt, ..b.items.map(i => [#image(i.file, width: 100%)#legende(i.caption)])) }
  else if b.type == "conformite" {
    for dom in b.domaines {
      block(sticky: true, strong(dom.nom + if dom.score != none { " — " + str(dom.score) + " %" } else { "" }))
      tableau(("Point de contrôle", "État", "Note"), dom.points.map(p => (p.label, p.libelle, p.note)))
    }
    legende(b.caption)
  }
  else if b.type == "tiles" {
    grid(columns: (1fr,) * calc.max(1, calc.min(b.items.len(), 4)), gutter: 8pt,
      ..b.items.map(i => block(width: 100%, stroke: 0.5pt + filet, inset: 8pt, [#text(size: 12pt, weight: "bold", txt(i.value)) \ #text(size: 8pt, fill: gris, txt(i.label))])))
  }
  else if b.type == "cards" {
    grid(columns: (1fr, 1fr), gutter: 8pt, ..b.items.map(i => block(width: 100%, stroke: 0.5pt + filet, inset: 9pt, [#strong(i.title) #list(..i.lines.map(l => [#l]))])))
  }
}

#let priorites = (critique: "Critique", haute: "Haute", moyenne: "Moyenne", basse: "Basse", faible: "Faible")
#let priorite(p) = priorites.at(txt(p), default: txt(p))

// ---- Couverture --------------------------------------------------------------
#v(5cm)
#line(length: 3cm, stroke: 3pt + accent)
#text(size: 28pt, weight: "bold", txt(d.title))

#text(size: 16pt, txt(d.client.name))

#text(fill: gris, txt(d.client.address))
#if d.client.logo != none { v(8pt); image(d.client.logo, height: 2.5cm) }
#v(1fr)
#grid(columns: (1fr, auto), align: bottom,
  [#strong(txt(d.author.company)) \ #text(fill: gris, txt(d.author.address)) \ #text(fill: gris, txt(d.date))],
  if d.brand.cover != none { image(d.brand.cover, height: 2.5cm) } else { image(d.brand.inner, height: 2cm) })
#pagebreak()

#if d.options.toc {
  outline(title: "Table des matières", depth: 2, indent: auto)
  pagebreak(weak: true)
}

// ---- Synthèse ----------------------------------------------------------------
#if d.at("synthese", default: none) != none {
  let s = d.synthese
  heading(numbering: none, outlined: false, "Synthèse")
  if s.global != none { encadre(accent, [Conformité globale : #strong(str(s.global) + " %")]) }
  if s.domaines.len() > 0 { tableau(("Domaine", "Conformité"), s.domaines.map(x => (x.nom, str(x.score) + " %"))) }
  if s.forts.len() > 0 { heading(level: 2, numbering: none, outlined: false, "Points forts"); list(..s.forts.map(x => [#x])) }
  if s.risques.len() > 0 { heading(level: 2, numbering: none, outlined: false, "Risques"); list(..s.risques.map(x => [#x])) }
  if s.urgentes.len() > 0 { heading(level: 2, numbering: none, outlined: false, "Actions urgentes"); list(..s.urgentes.map(x => [#x.ref — #x.title])) }
  pagebreak(weak: true)
}

// ---- Chapitres ---------------------------------------------------------------
#let preconisations() = {
  for r in d.recos.liste {
    if r.saut { pagebreak(weak: true) }
    heading(level: 2, outlined: false, numbering: none, txt(r.ref) + " — " + txt(r.title))
    text(size: 8.5pt, fill: gris, (priorite(r.priority), txt(r.theme), r.chapterRef, r.effort).filter(x => x != "" and x != "—").join(" · "))
    riche(r.body)
    let m = r.at("measures", default: none)
    if type(m) == dictionary and liste(m.at("content", default: ())).any(n => liste(n.at("content", default: ())).len() > 0) { encadre(accent, riche(m)) }
  }
  if d.plan.len() > 0 {
    heading(level: 2, outlined: false, numbering: none, "Plan d'action")
    tableau(("Réf.", "Priorité", "Effort", "Préconisation"), d.plan.map(p => (p.ref, priorite(p.priority), p.effort, p.title)))
  }
  if d.followUp.len() > 0 {
    heading(level: 2, outlined: false, numbering: none, "Suivi des préconisations précédentes")
    tableau(("Priorité", "État", "Préconisation"), d.followUp.map(f => (priorite(f.priority), f.status, f.title)))
  }
  if d.evolution.len() > 0 { list(..d.evolution.map(e => [#e])) }
}

#for ch in d.chapters {
  if ch.level == 1 { pagebreak(weak: true) }
  heading(level: ch.level, ch.title)
  // repère de l'aperçu : défilement et zone cliquable du titre
  context {
    let h = query(selector(heading).before(here())).last()
    let p = h.location().position()
    let haut = measure(width: 21cm - 4.4cm, h).height
    [#metadata((id: ch.id, level: ch.level, page: here().page(), y: here().position().y.pt(), top: p.y.pt(), bottom: (p.y + haut).pt(), x: p.x.pt())) <chap>]
  }
  for b in ch.blocks { bloc(b) }
  if ch.kind == "recos" { preconisations() }
}

#let dc = d.docControl
#if dc.diffusion.len() + dc.history.len() > 0 {
  pagebreak(weak: true)
  if dc.diffusion.len() > 0 { heading(numbering: none, outlined: false, "Diffusion"); tableau(range(dc.diffusion.first().len()).map(i => ""), dc.diffusion) }
  if dc.history.len() > 0 { heading(numbering: none, outlined: false, "Versions"); tableau(("Auteur", "Version", "Date", "Objet").slice(0, dc.history.first().len()), dc.history) }
}
