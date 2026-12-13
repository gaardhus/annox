// Annotated text in the editor: tinted ranges, suggestions drawn inline,
// labels at the end of lines, others' cursors, and a notice about
// annotations that could not be located.

import { isDeepStrictEqual } from "node:util";
import * as vscode from "vscode";
import { type Store, approvalCount, firstLine, isConflicted, isOrphaned, isUnread, key, rangeOf, tagLine, toRange } from "./store.ts";
import type { AnnotationView } from "./types.ts";
import { pieces, suggestionDiff, type SuggestionView } from "./worddiff.ts";

const color = (id: string) => new vscode.ThemeColor(id);

function underline(themeColor: string): vscode.DecorationRenderOptions {
  return {
    textDecoration: `underline wavy var(--vscode-${themeColor.replace(".", "-")})`,
    overviewRulerColor: color(themeColor),
    overviewRulerLane: vscode.OverviewRulerLane.Right,
  };
}

export class Decorations implements vscode.Disposable {
  private readonly types = {
    // A comment's text is tinted and underlined: the underline says there's a
    // note to read. A highlight, a comment with nothing to read, is only tinted.
    comment: vscode.window.createTextEditorDecorationType({
      backgroundColor: color("annox.commentBackground"),
      textDecoration: "underline solid var(--vscode-annox-commentUnderline)",
      overviewRulerColor: color("annox.commentBackground"),
      overviewRulerLane: vscode.OverviewRulerLane.Center,
    }),
    highlight: vscode.window.createTextEditorDecorationType({
      backgroundColor: color("annox.commentBackground"),
      overviewRulerColor: color("annox.commentBackground"),
      overviewRulerLane: vscode.OverviewRulerLane.Center,
    }),
    suggestion: vscode.window.createTextEditorDecorationType({
      backgroundColor: color("annox.suggestionBackground"),
      overviewRulerColor: color("annox.suggestionBackground"),
      overviewRulerLane: vscode.OverviewRulerLane.Center,
    }),
    draft: vscode.window.createTextEditorDecorationType({
      backgroundColor: color("annox.draftBackground"),
      overviewRulerColor: color("annox.draftBackground"),
      overviewRulerLane: vscode.OverviewRulerLane.Center,
    }),
    stale: vscode.window.createTextEditorDecorationType(underline("editorWarning.foreground")),
    // Where an orphaned annotation probably went (§3.7.4).
    suggested: vscode.window.createTextEditorDecorationType({
      textDecoration: "underline dashed var(--vscode-editorWarning-foreground)",
      overviewRulerColor: color("editorWarning.foreground"),
      overviewRulerLane: vscode.OverviewRulerLane.Right,
    }),
    conflict: vscode.window.createTextEditorDecorationType(underline("editorError.foreground")),
    point: vscode.window.createTextEditorDecorationType({
      before: { contentText: "◆", color: color("annox.pointForeground"), margin: "0 1px" },
    }),
    // Like the diff editor: a light tint on the whole change, and a stronger
    // one on the words that changed.
    deletion: vscode.window.createTextEditorDecorationType({
      textDecoration: "line-through",
      color: color("annox.deletionForeground"),
      backgroundColor: color("diffEditor.removedLineBackground"),
    }),
    wordDeletion: vscode.window.createTextEditorDecorationType({
      backgroundColor: color("diffEditor.removedTextBackground"),
    }),
    // One per piece of the inserted text, so the words that changed can have
    // their own tint; pieces at the same position are drawn in order.
    insertion: vscode.window.createTextEditorDecorationType({
      after: { color: color("annox.insertionForeground"), backgroundColor: color("diffEditor.insertedLineBackground") },
      rangeBehavior: vscode.DecorationRangeBehavior.ClosedClosed,
    }),
    label: vscode.window.createTextEditorDecorationType({
      after: { color: color("annox.labelForeground"), margin: "0 0 0 2em", fontStyle: "italic" },
    }),
    presenceRange: vscode.window.createTextEditorDecorationType({
      backgroundColor: color("annox.presenceBackground"),
    }),
    presence: vscode.window.createTextEditorDecorationType({
      before: {
        color: color("annox.presenceForeground"),
        backgroundColor: color("annox.presenceBackground"),
        margin: "0 2px 0 0",
      },
    }),
  };
  private readonly disposables: vscode.Disposable[] = [];
  private readonly hints = new WeakMap<vscode.TextDocument, vscode.InlayHint[]>();
  private readonly hintsChanged = new vscode.EventEmitter<void>();
  private readonly codeLensChanged = new vscode.EventEmitter<void>();
  /** Whether annotations and others' cursors are drawn. Documents in
   * suggestion mode draw theirs regardless. */
  private shown = true;
  private readonly views = new Map<vscode.TextDocument, { view?: SuggestionView; flipped: Set<string> }>();

  constructor(
    private readonly store: Store,
    /** Whether suggestions in the document are drawn inline. */
    private readonly inline: (uri: string) => boolean,
  ) {
    this.disposables.push(
      store.onDidChange((uri) => {
        this.renderUri(uri);
        this.codeLensChanged.fire();
      }),
      store.onDidChangePeers(() => this.renderAll()),
      vscode.window.onDidChangeVisibleTextEditors(() => this.renderAll()),
      vscode.workspace.onDidCloseTextDocument((doc) => this.views.delete(doc)),
      vscode.workspace.onDidChangeConfiguration((e) => {
        if (e.affectsConfiguration("annox.suggestionView")) this.views.clear();
        if (e.affectsConfiguration("annox") || e.affectsConfiguration("editor.wordWrap") || e.affectsConfiguration("editor.inlayHints.enabled")) {
          this.renderAll();
        }
      }),
      this.hintsChanged,
      vscode.languages.registerInlayHintsProvider({ scheme: "file" }, {
        onDidChangeInlayHints: this.hintsChanged.event,
        provideInlayHints: (doc, range) => this.hints.get(doc)?.filter((hint) => range.contains(hint.position)),
      }),
      vscode.languages.registerCodeLensProvider(
        { scheme: "file" },
        {
          onDidChangeCodeLenses: this.codeLensChanged.event,
          provideCodeLenses: (doc) => this.codeLenses(doc),
        },
      ),
      this.codeLensChanged,
    );
  }

  /** Shows or hides the decorations in every editor, toggling by default. */
  setShown(shown = !this.shown): boolean {
    this.shown = shown;
    this.renderAll();
    this.codeLensChanged.fire();
    return shown;
  }

  renderAll(): void {
    for (const editor of vscode.window.visibleTextEditors) this.render(editor);
  }

  renderUri(uri: string): void {
    for (const editor of vscode.window.visibleTextEditors) {
      if (key(editor.document.uri) === uri) this.render(editor);
    }
  }

  private diff(doc: vscode.TextDocument, range: vscode.Range, a: AnnotationView, config: vscode.WorkspaceConfiguration) {
    const overrides = this.views.get(doc);
    const view = overrides?.view ?? config.get<SuggestionView>("suggestionView", "auto");
    return suggestionDiff(doc.getText(range), a.edit?.replacement ?? "", view, overrides?.flipped.has(a.id), config.get<boolean>("wordDiff", true));
  }

  toggleSuggestionView(all: boolean): void {
    const editor = vscode.window.activeTextEditor;
    if (!editor) return;
    const doc = editor.document;
    const config = vscode.workspace.getConfiguration("annox", doc.uri);
    const hits = this.store.annotations(doc.uri).filter((a) => {
      if (a.kind !== "suggestion" || !a.applicable || a.status !== "open" || a.deleted) return false;
      const range = rangeOf(a);
      return range && (all || doc.validateRange(range).contains(editor.selection.active));
    });
    if (!hits.length) {
      void vscode.window.showInformationMessage(`annox: no applicable suggestion ${all ? "in this file" : "under the cursor"}`);
      return;
    }
    const overrides = this.views.get(doc) ?? { flipped: new Set<string>() };
    if (all) {
      const any = hits.some((a) => this.diff(doc, doc.validateRange(rangeOf(a)!), a, config).interleaved);
      overrides.view = any ? "blocks" : "interleaved";
      overrides.flipped.clear();
      vscode.window.setStatusBarMessage(`annox: suggestions in this file drawn ${any ? "as blocks" : "interleaved"}`, 2000);
    } else {
      for (const a of hits) {
        if (!overrides.flipped.delete(a.id)) overrides.flipped.add(a.id);
      }
    }
    this.views.set(doc, overrides);
    this.renderUri(key(doc.uri));
    if (!this.inline(key(doc.uri)) && !config.get<boolean>("inlineSuggestions", true)) {
      void vscode.window.showInformationMessage("annox: enable suggestion mode or annox.inlineSuggestions to see inline suggestions.");
    }
  }

  private codeLenses(doc: vscode.TextDocument): vscode.CodeLens[] {
    if (!this.shown) return [];
    const orphans = this.store.annotations(doc.uri).filter((a) => a.status === "open" && isOrphaned(a)).length;
    if (orphans === 0) return [];
    const title = `$(warning) ${orphans} annotation${orphans === 1 ? "" : "s"} could not be located`;
    return [new vscode.CodeLens(new vscode.Range(0, 0, 0, 0), { title, command: "annox.orphans" })];
  }

  render(editor: vscode.TextEditor): void {
    const doc = editor.document;
    const uri = key(doc.uri);
    const config = vscode.workspace.getConfiguration("annox", doc.uri);
    // Decorations attached with `after` take up space outside the editor's
    // wrap calculation. Native inlay hints participate in line layout.
    const settings = vscode.workspace.getConfiguration("editor", doc);
    const wrap = settings.get<string>("wordWrap", "off") !== "off";
    const useHints = wrap && settings.get<string>("inlayHints.enabled", "on") === "on";
    const hints: vscode.InlayHint[] = [];
    const labels = config.get<boolean>("labels", true);
    const inline = this.inline(uri) || config.get<boolean>("inlineSuggestions", true);
    const ranges: Record<keyof typeof this.types, vscode.DecorationOptions[]> = {
      comment: [],
      highlight: [],
      suggestion: [],
      draft: [],
      stale: [],
      suggested: [],
      conflict: [],
      point: [],
      deletion: [],
      wordDeletion: [],
      insertion: [],
      label: [],
      presenceRange: [],
      presence: [],
    };
    const labelled = new Map<number, string[]>();
    const shown = this.shown || this.inline(uri);
    for (const a of shown ? this.store.annotations(doc.uri) : []) {
      const s = a.resolution?.suggested;
      if (s && !a.resolution?.range && a.status === "open" && !a.deleted) {
        const what = a.kind === "suggestion" ? `→ ${a.edit?.replacement ?? ""}` : (firstLine(a.body) || tagLine(a) || "highlight");
        const range = doc.validateRange(toRange(s.range));
        ranges.suggested.push({ range, hoverMessage: `Orphaned ${a.kind} may belong here: ${what} (annox: Fix Annotations That Could Not Be Located)` });
        if (labels) {
          const line = range.start.line;
          labelled.set(line, [...(labelled.get(line) ?? []), `⚠ orphaned: ${what}`]);
        }
      }
      const r = rangeOf(a);
      if (!r || a.status !== "open" || a.deleted) continue;
      const range = doc.validateRange(r);
      let label = a.kind === "suggestion" ? `→ ${a.edit?.replacement ?? ""}` : (firstLine(a.body) || tagLine(a));
      if (a.kind === "suggestion" && a.applicable && inline) {
        const { edits, words } = this.diff(doc, range, a, config);
        const start = doc.offsetAt(range.start);
        for (const edit of edits) {
          const end = doc.positionAt(start + edit.end);
          if (edit.start !== edit.end) ranges.deletion.push({ range: new vscode.Range(doc.positionAt(start + edit.start), end) });
          if (wrap && edit.text) {
            if (useHints) {
              const hint = new vscode.InlayHint(end, edit.text.replace(/\r?\n/g, "↵"));
              hint.tooltip = edit.text;
              hints.push(hint);
            } else {
              ranges.insertion.push({
                range: new vscode.Range(end, end),
                renderOptions: { after: { contentText: "…" } },
                hoverMessage: edit.text,
              });
            }
            continue;
          }
          for (const piece of pieces(edit.text, words.inserted)) {
            const after: vscode.ThemableDecorationAttachmentRenderOptions = { contentText: piece.text.replace(/\r?\n/g, "↵") };
            if (piece.changed) after.backgroundColor = color("diffEditor.insertedTextBackground");
            ranges.insertion.push({ range: new vscode.Range(end, end), renderOptions: { after } });
          }
        }
        for (const [i, j] of words.deleted) {
          ranges.wordDeletion.push({ range: new vscode.Range(doc.positionAt(start + i), doc.positionAt(start + j)) });
        }
        label = firstLine(a.body) || tagLine(a);
        if (isConflicted(a)) ranges.conflict.push({ range });
      } else if (range.isEmpty) {
        ranges.point.push({ range });
      } else {
        ranges[group(a)].push({ range });
      }
      if (labels && label) {
        const replies = a.replies?.length ?? 0;
        let text = replies > 0 ? `${label} (+${replies})` : label;
        const approved = approvalCount(a);
        if (approved > 0) text = `${text} 👍${approved}`;
        if (a.local) text = `[draft] ${text}`;
        if (isUnread(a)) text = `● ${text}`;
        const line = range.start.line;
        labelled.set(line, [...(labelled.get(line) ?? []), text]);
      }
    }
    for (const [line, texts] of labelled) {
      const end = doc.lineAt(line).range.end;
      if (wrap) {
        if (useHints) {
          const hint = new vscode.InlayHint(end, texts.join(" · ").replace(/\r?\n/g, "↵"));
          hint.paddingLeft = true;
          hint.tooltip = texts.join("\n");
          hints.push(hint);
        }
        continue;
      }
      ranges.label.push({
        range: new vscode.Range(end, end),
        renderOptions: { after: { contentText: truncate(texts.join(" · "), 120) } },
      });
    }
    // Peer cursor movement also repaints decorations. Avoid invalidating
    // every editor's hints when the actual suggestions haven't changed.
    if (!isDeepStrictEqual(hints, this.hints.get(doc) ?? [])) {
      if (hints.length) this.hints.set(doc, hints);
      else this.hints.delete(doc);
      this.hintsChanged.fire();
    }
    for (const peer of this.shown ? this.store.peers : []) {
      if (!peer.textDocument || !peer.range || key(peer.textDocument.uri) !== uri) continue;
      const range = doc.validateRange(toRange(peer.range));
      const name = peer.author?.name ?? peer.author?.id ?? "someone";
      if (!range.isEmpty) ranges.presenceRange.push({ range, hoverMessage: name });
      ranges.presence.push({
        range: new vscode.Range(range.start, range.start),
        renderOptions: { before: { contentText: `▏${name}` } },
      });
    }
    for (const [name, type] of Object.entries(this.types)) {
      editor.setDecorations(type, ranges[name as keyof typeof this.types]);
    }
  }

  dispose(): void {
    for (const type of Object.values(this.types)) type.dispose();
    for (const d of this.disposables) d.dispose();
  }
}

function group(a: AnnotationView): "comment" | "highlight" | "suggestion" | "draft" | "stale" | "conflict" {
  if (isConflicted(a)) return "conflict";
  if (a.local) return "draft";
  if (a.kind === "suggestion") return a.applicable ? "suggestion" : "stale";
  return a.body || a.replies?.length ? "comment" : "highlight";
}

function truncate(s: string, n: number): string {
  return s.length > n ? `${s.slice(0, n - 1)}…` : s;
}
