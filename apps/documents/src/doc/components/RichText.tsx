import { collerEnTexteBrut } from '../../collage';
import { useRef, useState, type JSX } from 'react';
import { EditorContent, useEditor } from '@tiptap/react';
import StarterKit from '@tiptap/starter-kit';
import { TaskItem, TaskList } from '@tiptap/extension-list';
import type { RichDoc } from '../types';
import { Icon } from './ui';

interface Props {
  value: RichDoc;
  onChange: (doc: RichDoc) => void;
  /** présentation serrée (encadré, mesures à prendre) : l'allure seulement */
  compact?: boolean;
  /** nom du champ lu par les lecteurs d'écran : dit ce qu'on écrit, pas l'allure du champ */
  libelle: string;
}

/** Éditeur de texte riche : gras, italique, souligné, listes (puces, numérotées, cases à cocher), liens. */
export function RichText({ value, onChange, compact, libelle }: Props) {
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;
  const [linkOpen, setLinkOpen] = useState(false);
  const [href, setHref] = useState('');

  const editor = useEditor({
    extensions: [
      StarterKit.configure({
        heading: false,
        blockquote: false,
        codeBlock: false,
        horizontalRule: false,
        strike: false,
        link: { openOnClick: false, autolink: true },
      }),
      // liste de cases à cocher (imprimée « ☐ / ☑ » dans le rapport, voir renderdata.ts)
      TaskList,
      TaskItem.configure({ nested: true }),
    ],
    content: value,
    // nom de la zone de saisie pour les lecteurs d'écran
    editorProps: { attributes: { role: 'textbox', 'aria-multiline': 'true', 'aria-label': libelle }, handlePaste: collerEnTexteBrut },
    shouldRerenderOnTransaction: true,
    onUpdate: ({ editor }) => onChangeRef.current(editor.getJSON() as RichDoc),
  });

  if (!editor) return null;

  // boutons en icônes Tabler (BLO-5) : le nom reste lisible des lecteurs d'écran (aria-label), l'état par aria-pressed.
  // L'icône est écrite en clair à l'appel (<Icon name="bold" />) : scripts/make-icons.cjs ne recense que les noms en clair.
  const btn = (icone: JSX.Element, title: string, active: boolean, run: () => void) => (
    <button type="button" className={`rt-btn${active ? ' active' : ''}`} data-bulle={title} aria-label={title} aria-pressed={active} onMouseDown={(e) => e.preventDefault()} onClick={run}>
      {icone}
    </button>
  );

  const openLink = () => {
    setHref(editor.getAttributes('link').href ?? '');
    setLinkOpen((v) => !v);
  };
  const applyLink = () => {
    const url = href.trim();
    if (!url) editor.chain().focus().extendMarkRange('link').unsetLink().run();
    else editor.chain().focus().extendMarkRange('link').setLink({ href: /^[a-z]+:/i.test(url) ? url : `https://${url}` }).run();
    setLinkOpen(false);
  };

  return (
    <div className={`richtext${compact ? ' compact' : ''}`}>
      <div className="rt-toolbar">
        {btn(<Icon name="bold" />, 'Gras (Ctrl+B)', editor.isActive('bold'), () => editor.chain().focus().toggleBold().run())}
        {btn(<Icon name="italic" />, 'Italique (Ctrl+I)', editor.isActive('italic'), () => editor.chain().focus().toggleItalic().run())}
        {btn(<Icon name="underline" />, 'Souligné (Ctrl+U)', editor.isActive('underline'), () => editor.chain().focus().toggleUnderline().run())}
        <span className="rt-sep" />
        {btn(<Icon name="list" />, 'Liste à puces', editor.isActive('bulletList'), () => editor.chain().focus().toggleBulletList().run())}
        {btn(<Icon name="list-numbers" />, 'Liste numérotée', editor.isActive('orderedList'), () => editor.chain().focus().toggleOrderedList().run())}
        {btn(<Icon name="checklist" />, 'Liste de cases à cocher', editor.isActive('taskList'), () => editor.chain().focus().toggleTaskList().run())}
        <span className="rt-sep" />
        {btn(<Icon name="link" />, 'Insérer ou modifier un lien', editor.isActive('link') || linkOpen, openLink)}
      </div>
      {linkOpen && (
        <div className="rt-link">
          <input
            autoFocus
            aria-label="Adresse du lien"
            value={href}
            placeholder="https://… (vide pour retirer le lien)"
            onChange={(e) => setHref(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') applyLink();
              if (e.key === 'Escape') setLinkOpen(false);
            }}
          />
          <button type="button" className="uc-btn uc-btn--secondaire uc-btn--petit" onClick={applyLink}>
            Valider
          </button>
        </div>
      )}
      <EditorContent editor={editor} className="rt-content" />
    </div>
  );
}
