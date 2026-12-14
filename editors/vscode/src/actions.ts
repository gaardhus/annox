// User actions, sent to the server as `annox/*` requests (spec §6.6.2).
//
// Commands take what VS Code passes from a menu (a comment thread, a comment,
// or a reply being written), or an options object when run from a script or
// a test, or nothing, in which case they act on the cursor or selection.

import * as fs from "node:fs";
import * as path from "node:path";
import * as vscode from "vscode";
import type { Annox } from "./client.ts";
import { AnnoxComment, type Threads } from "./comments.ts";
import type { HistoryDocs, Scratch } from "./scratch.ts";
import { threadMarkdown } from "./view.ts";
import {
  APPROVAL,
  REACTIONS,
  type Store,
  authorName,
  describe,
  eventActions,
  fromRange,
  isConflicted,
  isOrphaned,
  isUnread,
  key,
  rangeOf,
  toRange,
} from "./store.ts";
import type { Suggesting } from "./suggesting.ts";
import type {
  AcceptResult,
  Author,
  AnnotationSymbol,
  AnnotationView,
  AnnotationsResult,
  CommitResult,
  ConflictEntry,
  HistoryEvent,
  PeopleResult,
  PublishResult,
  Range,
  RelatedResult,
  TagsResult,
  UnreadResult,
} from "./types.ts";

/** Options a command accepts when run with arguments. */
export interface Options {
  annotation?: string;
  body?: string;
  replacement?: string;
  range?: Range;
  local?: boolean;
  /** Act on every matching annotation in the document. */
  all?: boolean;
  /** Answer confirmation prompts in advance. */
  confirmed?: boolean;
  field?: string;
  value?: unknown;
  revert?: boolean;
  /** For a revert: apply it now (true) or leave it open (false), which skips the prompt. */
  accept?: boolean;
  root?: string;
  confirm?: boolean;
  /** A commit message, which skips the prompt. */
  message?: string;
  /** For react: the emoji, which skips the prompt. */
  reaction?: string;
  /** For tag: the tag, which skips the prompt. */
  tag?: string;
  /** For declaring a tag on the way: its description, which skips the prompt. */
  description?: string;
  /** For link: the other thread, which skips the prompt. */
  target?: string;
  /** For assign: who, as a handle, `@handle`, author id or `me`, which
   * skips the prompt. */
  person?: string;
  /** For declaring a person on the way: their handle, which skips the
   * prompt. */
  handle?: string;
  /** For tag, link and assign: remove the tag, link or assignee (true) or
   * add it (false), instead of toggling it. */
  removed?: boolean;
}

type Arg = vscode.CommentThread | AnnoxComment | vscode.CommentReply | Options | undefined;

function isReply(arg: Arg): arg is vscode.CommentReply {
  return !!arg && typeof arg === "object" && "thread" in arg && "text" in arg;
}

function isThread(arg: Arg): arg is vscode.CommentThread {
  return !!arg && typeof arg === "object" && "uri" in arg && "comments" in arg && !(arg instanceof AnnoxComment);
}

function options(arg: Arg): Options {
  return arg && !isReply(arg) && !isThread(arg) && !(arg instanceof AnnoxComment) ? arg : {};
}

/** The server's error for a tag the workspace hasn't declared (§6.6.4). */
const UNDECLARED_TAG = 1010;

/** The person among `people` that `who` names: `me`, a handle, `@handle`,
 * an author id or a name. Returns their handle if declared. */
function findPerson(people: PeopleResult, who: string): { handle?: string; person: Author } | undefined {
  const declared = Object.entries(people.declared);
  if (who === "me" && people.author) {
    const me = people.author;
    return { handle: declared.find(([, p]) => p.id === me.id)?.[0], person: me };
  }
  const handle = who.replace(/^@/, "");
  if (people.declared[handle]) return { handle, person: people.declared[handle] };
  const found = declared.find(([, p]) => p.id === who || p.name === who);
  return found ? { handle: found[0], person: found[1] } : undefined;
}

const info = (message: string) => void vscode.window.showInformationMessage(`annox: ${message}`);
const warn = (message: string) => void vscode.window.showWarningMessage(`annox: ${message}`);

/** Asks a yes/no question in a modal dialog. */
async function confirm(message: string, yes: string, detail?: string): Promise<boolean> {
  return (await vscode.window.showWarningMessage(message, { modal: true, detail }, yes)) === yes;
}

export class Actions {
  constructor(
    private readonly annox: Annox,
    private readonly store: Store,
    private readonly threads: Threads,
    private readonly suggesting: Suggesting,
    private readonly scratch: Scratch,
    private readonly history: HistoryDocs,
  ) {}

  register(): vscode.Disposable[] {
    const commands: Record<string, (arg?: Arg) => unknown> = {
      "annox.init": (arg) => this.init(options(arg)),
      "annox.comment": (arg) => this.comment(arg, false),
      "annox.draft": (arg) => this.comment(arg, true),
      "annox.highlight": (arg) => this.highlight(options(arg)),
      "annox.submitComment": (arg) => this.submitNew(arg as vscode.CommentReply, false),
      "annox.submitDraft": (arg) => this.submitNew(arg as vscode.CommentReply, true),
      "annox.cancelNewThread": (arg) => this.cancelNew(arg),
      "annox.suggest": (arg) => this.suggest(options(arg)),
      "annox.reply": (arg) => this.reply(arg),
      "annox.editAnnotation": (arg) => this.edit(arg),
      "annox.editComment": (arg) => this.threads.startEditing(arg as AnnoxComment),
      "annox.editExplanation": (arg) => this.threads.startEditing(arg as AnnoxComment),
      "annox.deleteComment": (arg) => this.deleteComment(arg as AnnoxComment),
      "annox.restore": (arg) => this.restore(options(arg)),
      "annox.saveComment": (arg) => this.saveComment(arg as AnnoxComment),
      "annox.cancelEditComment": (arg) => this.threads.stopEditing(arg as AnnoxComment),
      "annox.toggleSuggesting": () => this.toggleSuggesting(),
      "annox.undo": () => this.undo(),
      "annox.acceptSuggestion": (arg) => this.accept(arg),
      "annox.acceptAll": (arg) => this.accept({ ...options(arg), all: true }),
      "annox.rejectSuggestion": (arg) => this.setStatus(arg, "suggestion", "rejected", "Reject"),
      "annox.rejectAll": (arg) => this.setStatus({ ...options(arg), all: true }, "suggestion", "rejected", "Reject"),
      "annox.resolveThread": (arg) => this.setStatus(arg, "comment", "resolved", "Resolve"),
      "annox.resolveAll": (arg) => this.setStatus({ ...options(arg), all: true }, "comment", "resolved", "Resolve"),
      "annox.reopenThread": (arg) => this.reopen(arg),
      "annox.revertSuggestion": (arg) => this.revert(arg),
      "annox.approve": (arg) => this.approve(arg, false),
      "annox.unapprove": (arg) => this.approve(arg, true),
      "annox.react": (arg) => this.react(arg),
      "annox.tag": (arg) => this.tag(arg),
      "annox.link": (arg) => this.link(arg),
      "annox.assign": (arg) => this.assign(arg),
      "annox.related": (arg) => this.related(arg),
      "annox.publish": (arg) => this.publish(arg),
      "annox.publishAll": (arg) => this.publish({ ...options(arg), all: true }),
      "annox.showThread": (arg) => this.showThread(arg),
      "annox.list": () => this.list(),
      "annox.unread": () => this.unread(),
      "annox.markRead": (arg) => this.markRead(arg),
      "annox.markAllRead": () => this.markAllRead(),
      "annox.orphans": () => this.orphans(),
      "annox.reattach": (arg) => this.reattach(arg),
      "annox.retarget": (arg) => this.retarget(arg),
      "annox.resolveConflicts": (arg) => this.resolveConflict(arg),
      "annox.history": (arg) => this.showHistory(arg),
      "annox.showHere": (arg) => this.showHere(arg),
      "annox.open": (arg) => this.open(arg),
      "annox.commit": (arg) => this.commit(options(arg)),
      "annox.restartServer": () => this.annox.restart(),
    };
    // Clicking a reaction under a comment, or picking one, toggles yours.
    this.threads.controller.reactionHandler = async (comment, reaction) => {
      if (!(comment instanceof AnnoxComment)) return;
      await this.annox.request("annox/react", {
        annotation: comment.view.id,
        reaction: reaction.label,
        removed: reaction.authorHasReacted,
      });
    };
    return Object.entries(commands).map(([id, fn]) => vscode.commands.registerCommand(id, fn));
  }

  // Context ---------------------------------------------------------------

  /** The active editor, once its document is known to be in an annox
   * workspace. Says why not otherwise. */
  private async editor(): Promise<vscode.TextEditor | undefined> {
    const editor = vscode.window.activeTextEditor;
    if (!editor) {
      warn("open a file first");
      return undefined;
    }
    if (!this.annox.client) {
      await this.annox.start();
      if (!this.annox.client) return undefined;
    }
    if (!this.store.has(editor.document.uri)) await this.annox.fetch(editor.document.uri);
    if (!this.store.has(editor.document.uri)) {
      warn("this file is not in an annox workspace; run “annox: Initialize Workspace”");
      return undefined;
    }
    return editor;
  }

  /** Annotations whose range contains the cursor. */
  private underCursor(editor: vscode.TextEditor): AnnotationView[] {
    const pos = editor.selection.active;
    return this.store.annotations(editor.document.uri).filter((a) => {
      const r = rangeOf(a);
      return r !== undefined && editor.document.validateRange(r).contains(pos);
    });
  }

  private async pick(items: AnnotationView[], placeHolder: string): Promise<AnnotationView | undefined> {
    if (items.length <= 1) return items[0];
    const choice = await vscode.window.showQuickPick(
      items.map((a) => ({ label: describe(a), description: authorName(a), a })),
      { placeHolder },
    );
    return choice?.a;
  }

  /**
   * The annotation an action applies to: the thread or comment it was run
   * from, `annotation` in its options, or the one under the cursor matching
   * `keep` (asking if there are several).
   */
  private async target(
    arg: Arg,
    keep: (a: AnnotationView) => boolean,
    what: string,
  ): Promise<{ uri: vscode.Uri; view: AnnotationView } | undefined> {
    let id: string | undefined;
    if (isReply(arg)) id = this.threads.idOf(arg.thread);
    else if (isThread(arg) || arg instanceof AnnoxComment) id = this.threads.idOf(arg);
    else id = options(arg).annotation ?? (arg as { a?: AnnotationView } | undefined)?.a?.id;
    if (id) {
      let found = this.store.find(id);
      const active = vscode.window.activeTextEditor?.document.uri;
      if (!found && active) {
        // Pushed state can lag behind a request that just created it.
        await this.annox.fetch(active);
        found = this.store.find(id);
      }
      if (!found) {
        warn("that annotation is no longer here");
        return undefined;
      }
      return { uri: vscode.Uri.parse(found.uri), view: found.view };
    }
    const editor = await this.editor();
    if (!editor) return undefined;
    const hits = this.underCursor(editor).filter(keep);
    if (hits.length === 0) {
      info(`no ${what} under the cursor`);
      return undefined;
    }
    const view = await this.pick(hits, `Which ${what}?`);
    return view && { uri: editor.document.uri, view };
  }

  private textDocument(uri: vscode.Uri) {
    return { uri: this.annox.uri(uri) };
  }

  // Workspace -------------------------------------------------------------

  /** Creates an annox workspace (§5.3), by default at the git root of the
   * active file or the workspace folder, and restarts the server. */
  async init(opts: Options): Promise<void> {
    const root = opts.root ?? this.defaultRoot();
    if (!root) {
      warn("open a folder or a file first");
      return;
    }
    const dir = path.join(root, ".annox");
    if (fs.existsSync(path.join(dir, "annox.json"))) {
      info(`${root} is already an annox workspace`);
      return;
    }
    if (opts.confirm !== false && !(await confirm(`Create an annox workspace in ${root}?`, "Create"))) return;
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(path.join(dir, "annox.json"), '{ "format": 1 }\n');
    fs.writeFileSync(path.join(dir, ".gitignore"), "cache/\nlocal/\nsynced/\n");
    await this.annox.restart();
    info(`created a workspace in ${root}`);
  }

  private defaultRoot(): string | undefined {
    const uri = vscode.window.activeTextEditor?.document.uri;
    if (uri?.scheme === "file") {
      let dir = path.dirname(uri.fsPath);
      for (;;) {
        if (fs.existsSync(path.join(dir, ".git"))) return dir;
        const parent = path.dirname(dir);
        if (parent === dir) break;
        dir = parent;
      }
      const folder = vscode.workspace.getWorkspaceFolder(uri);
      if (folder) return folder.uri.fsPath;
      return path.dirname(uri.fsPath);
    }
    return vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
  }

  // Writing -----------------------------------------------------------------

  /** Comments on the selection or the cursor. Without a body, opens an empty
   * thread there to write it in. */
  async comment(arg: Arg, local: boolean): Promise<AnnotationView | undefined> {
    const opts = options(arg);
    const editor = await this.editor();
    if (!editor) return undefined;
    const range = opts.range ?? fromRange(editor.selection);
    if (opts.body === undefined) {
      const r = new vscode.Range(range.start.line, range.start.character, range.end.line, range.end.character);
      this.threads.openNew(editor.document.uri, r, local || !!opts.local);
      return undefined;
    }
    return this.create(editor.document.uri, range, opts.body, local || !!opts.local);
  }

  /** Highlights the selection: a comment with no body. */
  async highlight(opts: Options): Promise<AnnotationView | undefined> {
    const editor = await this.editor();
    if (!editor) return undefined;
    if (!opts.range && editor.selection.isEmpty) {
      void vscode.window.showWarningMessage("annox: select the text to highlight");
      return undefined;
    }
    return this.create(editor.document.uri, opts.range ?? fromRange(editor.selection), undefined, !!opts.local);
  }

  private async create(uri: vscode.Uri, range: Range, body: string | undefined, local: boolean) {
    const view = await this.annox.request<AnnotationView>("annox/create", {
      textDocument: this.textDocument(uri),
      kind: "comment",
      range,
      body,
      local,
    });
    if (view && body !== undefined) this.threads.reveal(view.id);
    return view;
  }

  /** Sends the comment written in a new, empty thread. */
  private async submitNew(reply: vscode.CommentReply, local: boolean): Promise<void> {
    const text = reply.text.trim();
    if (!text) return;
    const range = reply.thread.range ?? new vscode.Range(0, 0, 0, 0);
    const view = await this.create(reply.thread.uri, fromRange(range), reply.text, local);
    if (view) this.threads.discard(reply.thread);
  }

  private cancelNew(arg: Arg): void {
    const thread = isReply(arg) ? arg.thread : isThread(arg) ? arg : undefined;
    if (thread) this.threads.discard(thread);
  }

  /** Suggests replacing the selection, or inserting at the cursor. */
  async suggest(opts: Options): Promise<AnnotationView | undefined> {
    const editor = await this.editor();
    if (!editor) return undefined;
    const doc = editor.document;
    const range = opts.range ?? fromRange(editor.selection);
    const send = (replacement: string) =>
      this.annox.request<AnnotationView>("annox/create", {
        textDocument: this.textDocument(doc.uri),
        kind: "suggestion",
        range,
        replacement,
      });
    if (opts.replacement !== undefined) return send(opts.replacement);
    const original = doc.getText(
      new vscode.Range(range.start.line, range.start.character, range.end.line, range.end.character),
    );
    if (original.includes("\n")) {
      // Several lines: write the replacement in an editor, and save to send it.
      let created: AnnotationView | undefined;
      await this.scratch.open("Suggested text", original, doc.languageId, async (text) => {
        const view = created
          ? await this.retargetRequest(created.id, text)
          : await send(text);
        if (!view) throw new Error("the suggestion was not saved");
        created = view;
      });
      info("edit the suggested text and save (Ctrl+S) to send it");
      return undefined;
    }
    const replacement = await vscode.window.showInputBox({
      prompt: original ? `Replace “${original}” with` : "Insert",
      value: original,
    });
    if (replacement === undefined || replacement === original) return undefined;
    return send(replacement);
  }

  /** Re-targets suggestion `id` at its current range, with a new replacement. */
  private retargetRequest(id: string, replacement: string) {
    const range = this.store.find(id)?.view.resolution?.range;
    if (!range) return Promise.resolve(undefined);
    return this.annox.request<AnnotationView>("annox/retarget", { annotation: id, range, replacement });
  }

  /** Replies to a thread: the text written in its reply box, or `body`.
   * From the cursor without a body, opens the thread to reply in. */
  async reply(arg: Arg): Promise<AnnotationView | undefined> {
    const t = await this.target(arg, () => true, "thread");
    if (!t) return undefined;
    const body = isReply(arg) ? arg.text : options(arg).body;
    if (body === undefined) {
      this.threads.reveal(t.view.id);
      return undefined;
    }
    if (!body.trim()) return undefined;
    return this.annox.request<AnnotationView>("annox/reply", { parent: t.view.id, body });
  }

  private async saveComment(comment: AnnoxComment): Promise<void> {
    const body = typeof comment.body === "string" ? comment.body : comment.body.value;
    const view = await this.annox.request<AnnotationView>("annox/edit", {
      annotation: comment.view.id,
      body: body.trim() === "" ? null : body,
    });
    if (view) this.threads.stopEditing(comment);
  }

  /** Edits the replacement of a suggestion in an editor beside this one, or
   * the text of a comment in its thread. */
  async edit(arg: Arg): Promise<void> {
    if (arg instanceof AnnoxComment && !(arg.root && arg.view.kind === "suggestion")) {
      this.threads.startEditing(arg);
      return;
    }
    const t = await this.target(arg, (a) => a.status === "open", "annotation to edit");
    if (!t) return;
    const a = t.view;
    if (a.kind === "comment") {
      this.threads.reveal(a.id);
      const thread = this.threads.threadOf(a.id);
      const root = thread?.comments[0];
      if (root instanceof AnnoxComment) this.threads.startEditing(root);
      return;
    }
    if (!a.applicable) {
      warn("this suggestion is stale; re-target it at the text it should replace");
      return;
    }
    const opts = options(arg);
    if (opts.replacement !== undefined) {
      await this.retargetRequest(a.id, opts.replacement);
      return;
    }
    const doc = await vscode.workspace.openTextDocument(t.uri);
    await this.scratch.open("Suggested text", a.edit?.replacement ?? "", doc.languageId, async (text) => {
      const before = this.store.find(a.id)?.view;
      const view = await this.retargetRequest(a.id, text);
      if (!view) throw new Error("the suggestion was not saved");
      const range = before?.resolution?.range;
      if (range) this.suggesting.pushUndo(t.uri, { id: a.id, range, replacement: before?.edit?.replacement });
    });
  }

  // Suggestion mode -----------------------------------------------------------

  private async toggleSuggesting(): Promise<void> {
    const editor = await this.editor();
    if (editor) await this.suggesting.toggle(editor);
  }

  private async undo(): Promise<void> {
    const editor = vscode.window.activeTextEditor;
    if (editor) await this.suggesting.undo(editor);
  }

  // Status ----------------------------------------------------------------

  /** The open annotations of `kind` in the document: those touching the
   * selection unless `all`. */
  private openInDocument(editor: vscode.TextEditor, kind: string, all: boolean): AnnotationView[] {
    const sel = editor.selection;
    return this.store.annotations(editor.document.uri).filter((a) => {
      const r = rangeOf(a);
      if (a.kind !== kind || a.status !== "open" || !r) return false;
      return all || editor.document.validateRange(r).intersection(sel) !== undefined;
    });
  }

  /** Accepts the suggestion of the thread, under the cursor, every one
   * touching the selection, or with `all` every one in the document. */
  async accept(arg: Arg): Promise<unknown> {
    const opts = options(arg);
    const fromThread = isThread(arg) || isReply(arg) || arg instanceof AnnoxComment || !!opts.annotation;
    const editor = vscode.window.activeTextEditor;
    if (!fromThread && (opts.all || (editor && !editor.selection.isEmpty))) {
      const e = await this.editor();
      if (!e) return undefined;
      await this.suggesting.flush(e.document.uri);
      return this.acceptAll(e, this.openInDocument(e, "suggestion", !!opts.all), opts.confirmed);
    }
    const t = await this.target(arg, (a) => a.kind === "suggestion" && a.status === "open", "suggestion");
    if (!t) return undefined;
    await this.suggesting.flush(t.uri);
    return this.annox.request<AnnotationView>("annox/accept", { annotation: t.view.id });
  }

  /**
   * Accepts several suggestions as one edit that a single undo reverts, and
   * reports the ones the server skipped. Suggestions found by partial context
   * (steps 3 and 5) need `confirmed`, which is asked for once for the whole
   * batch if it isn't given (§4.3).
   */
  private async acceptAll(editor: vscode.TextEditor, suggestions: AnnotationView[], confirmed?: boolean) {
    if (suggestions.length === 0) {
      info("no suggestions to accept");
      return undefined;
    }
    // Pushed state can lag behind the document; resolve against it now. The
    // server remembers `includeClosed` for later pushes, so keep asking for it.
    const fresh = await this.annox.request<{ annotations: AnnotationView[] }>("annox/annotations", {
      textDocument: this.textDocument(editor.document.uri),
      includeClosed: true,
    });
    if (!fresh) return undefined;
    const wanted = new Set(suggestions.map((a) => a.id));
    let current = fresh.annotations.filter((a) => wanted.has(a.id) && a.resolution?.range);
    const partial = current.filter((a) => a.resolution?.step === 3 || a.resolution?.step === 5).length;
    if (partial > 0 && confirmed === undefined) {
      const all = `Accept All ${current.length}`;
      const rest = `Accept Only the Other ${current.length - partial}`;
      const one = partial === 1;
      const choice = await vscode.window.showWarningMessage(
        `${partial} of these suggestion${one ? "" : "s"} moved because the text around ${one ? "it" : "them"} changed.`,
        { modal: true, detail: `Check ${one ? "it is" : "they are"} shown in the right place.` },
        ...(partial < current.length ? [all, rest] : [all]),
      );
      if (!choice) return undefined;
      confirmed = choice === all;
    }
    current = current.sort((a, b) => {
      const ra = rangeOf(a) as vscode.Range;
      const rb = rangeOf(b) as vscode.Range;
      return ra.start.compareTo(rb.start);
    });
    const result = await this.annox.request<{ results: AcceptResult[] }>("annox/acceptAll", {
      annotations: current.map((a) => a.id),
      confirmed: confirmed ?? false,
    });
    if (!result) return undefined;
    let accepted = 0;
    const skipped = new Map<string, number>();
    for (const r of result.results ?? []) {
      if ("error" in r) {
        const e = r.error as { message?: string } | string;
        const message = typeof e === "object" && e?.message ? e.message : String(e);
        skipped.set(message, (skipped.get(message) ?? 0) + 1);
      } else {
        accepted++;
      }
    }
    const parts = [`accepted ${accepted}`];
    for (const [message, n] of skipped) parts.push(`skipped ${n} (${message})`);
    (skipped.size ? warn : info)(parts.join("; "));
    return result;
  }

  /**
   * Sets `status` on the annotation of the thread or under the cursor, or,
   * with a selection or `all`, on every open annotation of `kind` touching
   * the selection or in the document, after asking once.
   */
  private async setStatus(arg: Arg, kind: string, status: string, verb: string): Promise<void> {
    const opts = options(arg);
    const fromThread = isThread(arg) || isReply(arg) || arg instanceof AnnoxComment || !!opts.annotation;
    const editor = vscode.window.activeTextEditor;
    if (!fromThread && (opts.all || (editor && !editor.selection.isEmpty))) {
      const e = await this.editor();
      if (!e) return;
      const items = this.openInDocument(e, kind, !!opts.all);
      if (items.length === 0) {
        info(`no ${kind}s to ${verb.toLowerCase()}`);
        return;
      }
      if (items.length > 1 && !opts.confirmed) {
        if (!(await confirm(`${verb} ${items.length} ${kind}s?`, `${verb} All ${items.length}`))) return;
      }
      const results = await Promise.all(
        items.map((a) => this.annox.request("annox/setStatus", { annotation: a.id, status }, true)),
      );
      const failed = results.filter((r) => r === undefined).length;
      (failed ? warn : info)(`${status} ${items.length - failed}${failed ? `; ${failed} failed` : ""}`);
      return;
    }
    const t = await this.target(arg, (a) => a.kind === kind && a.status === "open", kind);
    if (t) await this.annox.request("annox/setStatus", { annotation: t.view.id, status });
  }

  /** Approves the open suggestion of the thread or under the cursor with a
   * 👍 (§4.4.2), or with `removed` withdraws the approval. */
  private async approve(arg: Arg, removed: boolean): Promise<void> {
    const t = await this.target(arg, (a) => a.kind === "suggestion" && a.status === "open", "open suggestion");
    if (t) await this.annox.request("annox/react", { annotation: t.view.id, reaction: APPROVAL, removed });
  }

  /** Adds a reaction to the annotation of the thread or under the cursor, or
   * removes it if it's already yours, asking which unless `reaction` is
   * given. Reactions to replies are made under the reply itself. */
  private async react(arg: Arg): Promise<void> {
    const t = await this.target(arg, () => true, "annotation");
    if (!t) return;
    const own = t.view.ownReactions ?? [];
    let reaction = options(arg).reaction;
    if (!reaction) {
      const offered = [...new Set([...REACTIONS, ...Object.keys(t.view.reactions ?? {})])];
      const choice = await vscode.window.showQuickPick(
        offered.map((r) => ({
          label: r,
          description: own.includes(r) ? "yours; pick to remove" : undefined,
          detail: t.view.reactions?.[r]?.map((x) => authorName(x)).join(", ") || undefined,
        })),
        { placeHolder: `React to ${describe(t.view)}` },
      );
      reaction = choice?.label;
    }
    if (!reaction) return;
    await this.annox.request("annox/react", { annotation: t.view.id, reaction, removed: own.includes(reaction) });
  }

  // Tags and links ----------------------------------------------------------

  /** Adds a tag to the thread or the one under the cursor, or removes one it
   * has, picked from the workspace's declared tags unless `tag` is given.
   * "Declare a new tag…" declares one first (§5.3.1). */
  private async tag(arg: Arg): Promise<void> {
    const t = await this.target(arg, () => true, "thread");
    if (!t) return;
    const opts = options(arg);
    const have = t.view.tags ?? [];
    let tag = opts.tag?.trim().replace(/^#/, "");
    if (!tag) {
      const tags = await this.annox.request<TagsResult>("annox/tags", { textDocument: this.textDocument(t.uri) });
      if (!tags) return;
      const names = [...new Set([...have, ...Object.keys(tags.declared)])].sort();
      const choice = await vscode.window.showQuickPick(
        [
          ...names.map((name) => ({
            label: `#${name}`,
            description: have.includes(name) ? "on this thread; pick to remove" : undefined,
            detail: tags.declared[name]?.description,
            name,
          })),
          { label: "$(add) Declare a new tag…", name: undefined },
        ],
        { placeHolder: `Tag ${describe(t.view)}`, matchOnDetail: true },
      );
      if (!choice) return;
      tag = choice.name ?? (await this.declareTag(t.uri, undefined, opts.description));
      if (!tag) return;
    }
    await this.sendTag(t.uri, t.view.id, tag, opts.removed ?? have.includes(tag), opts);
  }

  /** Sends `annox/tag`. A tag the workspace hasn't declared is refused, so
   * offer to declare it and try again (§6.6.4). */
  private async sendTag(uri: vscode.Uri, id: string, tag: string, removed: boolean, opts: Options): Promise<void> {
    const client = this.annox.client;
    if (!client) {
      warn("the annox server is not running");
      return;
    }
    try {
      await client.sendRequest("annox/tag", { annotation: id, tag, removed });
    } catch (e) {
      if ((e as { code?: number }).code !== UNDECLARED_TAG) {
        void vscode.window.showErrorMessage(`annox: tag failed: ${e instanceof Error ? e.message : String(e)}`);
        return;
      }
      const detail = "Declared tags are listed in .annox/annox.json and shared with everyone working on the files.";
      if (!opts.confirmed && !(await confirm(`#${tag} isn't declared in this workspace.`, "Declare", detail))) return;
      if (await this.declareTag(uri, tag, opts.description)) await this.sendTag(uri, id, tag, removed, opts);
    }
  }

  /** Declares a tag in the workspace of `uri` (§5.3.1), asking for its name
   * unless given and for an optional description. Returns the tag, or
   * nothing if cancelled or refused. */
  private async declareTag(uri: vscode.Uri, name?: string, description?: string): Promise<string | undefined> {
    const tag = (
      name ??
      (await vscode.window.showInputBox({
        prompt: "New tag",
        placeHolder: "e.g. question",
        validateInput: (v) => (/^#?[^\s,]*$/.test(v.trim()) ? undefined : "A tag has no spaces or commas"),
      }))
    )
      ?.trim()
      .replace(/^#/, "");
    if (!tag) return undefined;
    const text = description ?? (await vscode.window.showInputBox({ prompt: `Describe #${tag} (optional)` }));
    if (text === undefined) return undefined;
    const params = { textDocument: this.textDocument(uri), tag, description: text.trim() || undefined };
    return (await this.annox.request("annox/declareTag", params)) ? tag : undefined;
  }

  // Assignees ---------------------------------------------------------------

  /** Assigns the thread or the one under the cursor to someone, or
   * unassigns someone assigned, picked from the workspace's declared people
   * unless `person` is given. "Declare someone…" declares one first
   * (§5.3.2). */
  private async assign(arg: Arg): Promise<void> {
    const t = await this.target(arg, () => true, "thread");
    if (!t) return;
    const opts = options(arg);
    const people = await this.annox.request<PeopleResult>("annox/people", { textDocument: this.textDocument(t.uri) });
    if (!people) return;
    const assigned = new Set((t.view.assignees ?? []).map((p) => p.id));
    const me = people.author?.id;
    let person: Author | undefined;
    if (opts.person) {
      const found = findPerson(people, opts.person);
      // Someone assigned but no longer declared can still be unassigned.
      const old = (t.view.assignees ?? []).find((p) => p.id === opts.person || p.name === opts.person);
      if (found?.handle || (old && opts.removed !== false)) {
        person = found?.handle ? found.person : old;
      } else {
        const who = found?.person.name ?? found?.person.id ?? opts.person.replace(/^@/, "");
        const detail = "Declared people are listed in .annox/annox.json and shared with everyone working on the files.";
        if (!opts.confirmed && !(await confirm(`${who} isn't declared in this workspace.`, "Declare", detail))) return;
        const id = found?.person.id ?? (opts.person.includes(":") ? opts.person : undefined);
        const handle = opts.handle ?? (id ? undefined : opts.person.replace(/^@/, ""));
        person = await this.declarePerson(t.uri, { handle, id, name: found?.person.name });
      }
    } else {
      const entries = Object.entries(people.declared).sort(([a], [b]) => a.localeCompare(b));
      const choice = await vscode.window.showQuickPick(
        [
          ...entries.map(([handle, p]) => ({
            label: `@${handle}`,
            description: [p.name, p.id === me ? "you" : "", assigned.has(p.id) ? "assigned; pick to unassign" : ""]
              .filter(Boolean)
              .join(" · "),
            detail: p.id,
            person: p as Author | undefined,
          })),
          // Assignees no longer declared can still be unassigned.
          ...(t.view.assignees ?? [])
            .filter((p) => !entries.some(([, d]) => d.id === p.id))
            .map((p) => ({ label: p.name ?? p.id, description: "assigned; pick to unassign", detail: p.id, person: p })),
          { label: "$(add) Declare someone…", description: undefined, detail: undefined, person: undefined },
        ],
        { placeHolder: `Assign ${describe(t.view)} to…`, matchOnDescription: true, matchOnDetail: true },
      );
      if (!choice) return;
      person = choice.person ?? (await this.declarePerson(t.uri, {}));
    }
    if (!person) return;
    const removed = opts.removed ?? assigned.has(person.id);
    await this.annox.request("annox/assign", { annotation: t.view.id, assignee: person.id, removed });
  }

  /** Declares a person in the workspace of `uri` (§5.3.2), asking for what
   * isn't given: their handle, then their author id, where none declares the
   * user, then their name. Returns them, or nothing if cancelled. */
  private async declarePerson(uri: vscode.Uri, given: { handle?: string; id?: string; name?: string }): Promise<Author | undefined> {
    const handle = (
      given.handle ??
      (await vscode.window.showInputBox({
        prompt: "Handle to assign them by",
        placeHolder: "e.g. ada",
        validateInput: (v) => (/^@?[^\s,@][^\s,]*$/.test(v.trim()) ? undefined : "A handle has no spaces or commas"),
      }))
    )
      ?.trim()
      .replace(/^@/, "");
    if (!handle) return undefined;
    let { id, name } = given;
    if (id === undefined) {
      const typed = await vscode.window.showInputBox({
        prompt: `Author id of @${handle}`,
        placeHolder: "e.g. mailto:ada@example.org; leave empty for you",
      });
      if (typed === undefined) return undefined;
      id = typed.trim() || undefined;
      if (id && name === undefined) {
        const typedName = await vscode.window.showInputBox({ prompt: `Name of @${handle} (optional)` });
        if (typedName === undefined) return undefined;
        name = typedName.trim() || undefined;
      }
    }
    const params = { textDocument: this.textDocument(uri), handle, id, name };
    const result = await this.annox.request<PeopleResult>("annox/declarePerson", params);
    return result?.declared[handle];
  }

  /** Where a thread of `annox/related` or a workspace symbol is, as
   * `path:line`. */
  private where(uri: string, range?: Range): string {
    const path = vscode.workspace.asRelativePath(vscode.Uri.parse(uri));
    return range ? `${path}:${range.start.line + 1}` : path;
  }

  /** Links the thread or the one under the cursor to another thread, picked
   * from the open threads of the whole workspace unless `target` is given,
   * or unlinks one already linked to it (§2.5.8). */
  private async link(arg: Arg): Promise<void> {
    const t = await this.target(arg, () => true, "thread");
    if (!t) return;
    const opts = options(arg);
    // linkedFrom omits deleted sources, which can still be unlinked.
    let target = opts.target;
    const [related, symbols] = await Promise.all([
      this.annox.request<RelatedResult>("annox/related", { annotation: t.view.id }),
      target ? undefined : this.annox.request<AnnotationSymbol[]>("workspace/symbol", {
        query: "",
        annoxDocument: this.textDocument(t.uri),
      }),
    ]);
    if (!related) return;
    const linked = new Set(related.annotations.map((r) => r.id));
    if (!target) {
      const items = [
        ...related.annotations.map((r) => ({
          label: r.annotation ? describe(r.annotation) : r.id,
          description: "linked; pick to unlink",
          detail: r.annotation && r.textDocument ? this.where(r.textDocument.uri, rangeOf(r.annotation)) : undefined,
          id: r.id,
        })),
        ...(symbols ?? []).flatMap((s) => {
          const id = s.data?.annotation;
          if (!id || id === t.view.id || linked.has(id)) return [];
          return [{ label: s.name, description: undefined, detail: this.where(s.location.uri, s.location.range), id }];
        }),
      ];
      if (items.length === 0) {
        info("no other open threads to link to");
        return;
      }
      const choice = await vscode.window.showQuickPick(items, {
        placeHolder: `Link ${describe(t.view)} to…`,
        matchOnDescription: true,
        matchOnDetail: true,
      });
      if (!choice) return;
      target = choice.id;
    }
    const removed = opts.removed ?? linked.has(target);
    await this.annox.request("annox/link", { annotation: t.view.id, target, removed });
  }

  /** Lists the threads linked to the thread or the one under the cursor, in
   * any file, and goes to the one picked (§2.5.8). */
  private async related(arg: Arg): Promise<void> {
    const t = await this.target(arg, () => true, "thread");
    if (!t) return;
    const result = await this.annox.request<RelatedResult>("annox/related", { annotation: t.view.id });
    if (!result) return;
    if (result.annotations.length === 0) {
      info("no linked threads");
      return;
    }
    const items = result.annotations.map((r) => {
      const a = r.annotation;
      if (!a || !r.textDocument) return { label: r.id, description: "unavailable", r };
      const state = a.deleted ? " · deleted" : a.status !== "open" ? ` · ${a.status}` : "";
      return {
        label: describe(a),
        description: `${authorName(a)}${state}`,
        detail: this.where(r.textDocument.uri, rangeOf(a)),
        r,
      };
    });
    const choice = await vscode.window.showQuickPick(items, {
      placeHolder: `Threads linked to ${describe(t.view)}`,
      matchOnDescription: true,
      matchOnDetail: true,
    });
    if (!choice) return;
    const { annotation, textDocument } = choice.r;
    if (!annotation || !textDocument) {
      warn("that thread isn't in this workspace's files");
      return;
    }
    this.seen(annotation);
    await this.revealAnnotation(vscode.Uri.parse(textDocument.uri), annotation);
    if (annotation.deleted) info("that thread is deleted; “annox: Restore Deleted Annotation” brings it back");
  }

  private async reopen(arg: Arg): Promise<void> {
    const t = await this.target(arg, (a) => a.status !== "open", "closed thread");
    if (t) await this.annox.request("annox/setStatus", { annotation: t.view.id, status: "open" });
  }

  /** Undoes an accepted suggestion with a new suggestion that restores the
   * original text (§4.3.4), applied now or left open for review. */
  /** Deletes a comment of a thread: a reply, or with the root the whole
   * thread. Deleting hides it, and the notification offers to undo that. */
  private async deleteComment(comment: AnnoxComment): Promise<void> {
    const what = comment.root ? `the ${comment.view.kind}` : "the reply";
    const deleted = await this.annox.request("annox/delete", { annotation: comment.view.id });
    if (deleted === undefined) return;
    // Not awaited: the notification stays until it's dismissed.
    void vscode.window.showInformationMessage(`annox: deleted ${what}`, "Undo").then((undo) => {
      if (undo) void this.annox.request("annox/restore", { annotation: comment.view.id });
    });
  }

  /** Restores a deleted comment, suggestion or reply of the active document,
   * asking which, most recently created first. */
  private async restore(opts: Options): Promise<void> {
    if (opts.annotation) {
      await this.annox.request("annox/restore", { annotation: opts.annotation });
      return;
    }
    const editor = await this.editor();
    if (!editor) return;
    const all = await this.annox.request<AnnotationsResult>("annox/annotations", {
      textDocument: this.textDocument(editor.document.uri),
      includeClosed: true,
      includeDeleted: true,
    });
    // Later pushes follow the last request: go back to the usual one.
    await this.annox.fetch(editor.document.uri);
    if (!all) return;
    // A deleted root brings its replies back with it, so only the replies of
    // roots that are shown are listed on their own.
    const deleted = all.annotations
      .flatMap((a) => (a.deleted ? [a] : (a.replies ?? []).filter((r) => r.deleted)))
      .sort((a, b) => b.id.localeCompare(a.id));
    if (deleted.length === 0) {
      info("nothing deleted in this file");
      return;
    }
    const choice = await vscode.window.showQuickPick(
      deleted.map((a) => ({ label: describe(a), description: authorName(a), a })),
      { placeHolder: "Restore which?" },
    );
    if (choice) await this.annox.request("annox/restore", { annotation: choice.a.id });
  }

  private async revert(arg: Arg): Promise<void> {
    const t = await this.target(
      arg,
      (a) => a.kind === "suggestion" && a.status === "accepted" && !this.store.isReverted(a.id),
      "accepted suggestion",
    );
    if (!t) return;
    let accept = options(arg).accept;
    if (accept === undefined) {
      const choice = await vscode.window.showQuickPick(
        [
          { label: "Revert now", description: "Restore the original text", accept: true },
          { label: "Suggest reverting", description: "Leave it open for review", accept: false },
        ],
        { placeHolder: `Revert “${describe(t.view).slice(0, 60)}”` },
      );
      if (!choice) return;
      accept = choice.accept;
    }
    await this.suggesting.flush(t.uri);
    await this.annox.request("annox/revert", { annotation: t.view.id, accept });
  }

  private async publishDrafts(uri: vscode.Uri, annotations: string[]): Promise<void> {
    const textDocument = this.textDocument(uri);
    const result = await this.annox.request<PublishResult>("annox/publish", {
      textDocument,
      annotations,
      returnRequired: true,
    });
    if (!result || Array.isArray(result)) return;
    // The server moved nothing. Retry only with the exact drafts shown here.
    const extra = result.required.map(({ path, annotation: a }) => {
      const line = a.resolution?.range?.start.line;
      const where = line === undefined ? path : `${path}:${line + 1}`;
      return `${where}${a.deleted ? " (deleted)" : ""}  ${describe(a)}`.replace(/[\r\n\t]/g, " ");
    });
    const detail = [
      "Link history, including removed links, refers to these additional drafts:",
      "",
      ...extra,
      "",
      "Publishing together also shares their replies.",
    ].join("\n");
    if (!(await confirm("Publish the selected drafts and these additional drafts?", "Publish Together", detail))) return;
    await this.annox.request("annox/publish", {
      textDocument,
      annotations: [...annotations, ...result.required.map((d) => d.annotation.id)],
    });
  }

  /** Publishes local drafts (§5.11): the one of the thread or under the
   * cursor, or with `all` every draft in the document. */
  private async publish(arg: Arg): Promise<void> {
    const opts = options(arg);
    if (opts.all) {
      const editor = await this.editor();
      if (!editor) return;
      const ids = this.store
        .annotations(editor.document.uri)
        .filter((a) => a.local)
        .map((a) => a.id);
      if (ids.length === 0) {
        info("no drafts to publish");
        return;
      }
      await this.publishDrafts(editor.document.uri, ids);
      return;
    }
    const t = await this.target(arg, (a) => !!a.local, "draft");
    if (t) await this.publishDrafts(t.uri, [t.view.id]);
  }

  /** Commits the workspace's annotation files to git (`annox/commit`), after
   * showing how many there are and letting the user edit the message. */
  private async commit(opts: Options): Promise<void> {
    const editor = await this.editor();
    if (!editor) return;
    const textDocument = { uri: this.annox.uri(editor.document.uri) };
    const planned = await this.annox.request<CommitResult>("annox/commit", { textDocument, dryRun: true });
    if (!planned) return;
    const n = planned.files;
    if (n === 0) {
      info("no annotation changes to commit");
      return;
    }
    const message =
      opts.message ??
      (await vscode.window.showInputBox({
        prompt: `Commit ${n} annotation file${n === 1 ? "" : "s"} to git`,
        value: planned.message ?? "",
      }));
    if (!message?.trim()) return;
    const result = await this.annox.request<CommitResult>("annox/commit", { textDocument, message });
    if (!result) return;
    if (!result.commit) info("no annotation changes to commit");
    else info(`committed ${result.commit.slice(0, 7)} ${message}`);
  }

  // Viewing -----------------------------------------------------------------

  /** Opens a thread and puts the cursor on its text. */
  private async revealAnnotation(uri: vscode.Uri, a: AnnotationView): Promise<void> {
    const doc = await vscode.workspace.openTextDocument(uri);
    const r = rangeOf(a);
    const editor = await vscode.window.showTextDocument(doc, { preserveFocus: false });
    if (r) {
      const range = doc.validateRange(r);
      editor.selection = new vscode.Selection(range.start, range.start);
      editor.revealRange(range, vscode.TextEditorRevealType.InCenterIfOutsideViewport);
    }
    this.threads.reveal(a.id);
  }

  /** Marks the thread of `a` read if it has unread changes and
   * `annox.markReadOnOpen` is on, now that the user is looking at it. */
  private seen(a: AnnotationView): void {
    if (!isUnread(a) || !vscode.workspace.getConfiguration("annox").get<boolean>("markReadOnOpen", true)) return;
    void this.annox.request("annox/markRead", { annotations: [a.id] }, true);
  }

  /** Goes to an annotation and opens its thread, or, if it has no place in
   * the text, shows the thread and its history beside the editor. */
  private async open(arg: Arg): Promise<void> {
    const t = await this.target(arg, () => true, "annotation");
    if (!t) return;
    this.seen(t.view);
    if (this.threads.threadOf(t.view.id)) {
      await this.revealAnnotation(t.uri, t.view);
      return;
    }
    const events = (await this.annox.request<HistoryEvent[]>("annox/history", { annotation: t.view.id })) ?? [];
    const actions = eventActions(events);
    const history = events.map((e, i) => `| ${e.time ?? ""} | ${authorName(e)} | ${actions[i].replace(/\|/g, "\\|")} |`);
    const text = [threadMarkdown(t.view, this.store), "## History", "", "| Time | Author | Action |", "| --- | --- | --- |", ...history, ""];
    await this.history.show(`${describe(t.view).slice(0, 40)}.md`, text.join("\n"));
  }

  private async showThread(arg: Arg): Promise<void> {
    const t = await this.target(arg, () => true, "annotation");
    if (!t) return;
    this.seen(t.view);
    this.threads.reveal(t.view.id);
  }

  /** Lists the threads others changed since the user last read them (§5.13),
   * across the workspace, open files or not, and goes to the one picked. */
  private async unread(): Promise<void> {
    if (!this.annox.client) await this.annox.start();
    const result = await this.annox.request<UnreadResult>("annox/unread", {});
    if (!result) return;
    const items = result.documents.flatMap((d) =>
      d.annotations.map((a) => {
        const uri = vscode.Uri.parse(d.textDocument.uri);
        const r = rangeOf(a);
        const replies = (a.replies ?? []).filter((x) => x.unread && !x.deleted).length;
        const news = [
          a.unread ? (a.status === "open" ? "new" : a.status) : "",
          replies ? `${replies} new repl${replies === 1 ? "y" : "ies"}` : "",
        ].filter(Boolean);
        const where = `${vscode.workspace.asRelativePath(uri)}${r ? `:${r.start.line + 1}` : ""}`;
        return { label: describe(a), description: `${authorName(a)} · ${news.join(", ")}`, detail: where, uri, a };
      }),
    );
    if (items.length === 0) {
      info("nothing unread");
      return;
    }
    const choice = await vscode.window.showQuickPick(items, {
      placeHolder: "annox: unread threads",
      matchOnDescription: true,
      matchOnDetail: true,
    });
    if (!choice) return;
    this.seen(choice.a);
    await this.revealAnnotation(choice.uri, choice.a);
  }

  /** Marks the thread it was run from, or the unread one under the cursor,
   * read (§5.13). */
  private async markRead(arg: Arg): Promise<void> {
    const t = await this.target(arg, isUnread, "unread thread");
    if (t) await this.annox.request("annox/markRead", { annotations: [t.view.id] });
  }

  /** Marks every thread in the workspace read (§5.13). */
  private async markAllRead(): Promise<void> {
    if (!this.annox.client) await this.annox.start();
    if (await this.annox.request("annox/markRead", { all: true })) info("marked everything read");
  }

  private async list(): Promise<void> {
    const editor = await this.editor();
    if (!editor) return;
    // Open annotations in document order, as nvim's quickfix list has them;
    // the annox view is where closed ones are. Orphans with a suggested
    // location sort there, and orphans with none come last.
    const at = (a: AnnotationView) => {
      const s = a.resolution?.suggested?.range;
      return rangeOf(a)?.start ?? (s ? toRange(s).start : undefined);
    };
    const items = this.store
      .annotations(editor.document.uri)
      .filter((a) => a.status === "open" && !a.deleted)
      .sort((x, y) => {
        const px = at(x);
        const py = at(y);
        return px && py ? px.compareTo(py) : px ? -1 : py ? 1 : 0;
      })
      .map((a) => {
        const r = rangeOf(a);
        const s = a.resolution?.suggested?.range;
        const where = r
          ? `line ${r.start.line + 1}`
          : s
            ? `could not be located, probably line ${s.start.line + 1}`
            : "could not be located";
        return { label: describe(a), description: `${authorName(a)} · ${where}`, a };
      });
    if (items.length === 0) {
      info("no open annotations in this file");
      return;
    }
    const choice = await vscode.window.showQuickPick(items, { placeHolder: "annox annotations", matchOnDescription: true });
    if (choice) await this.revealAnnotation(editor.document.uri, choice.a);
  }

  /** Lists annotations whose text could not be found (§3.7.3), to fix one
   * at a time or to resolve every orphaned comment at once. Picking one
   * offers what applies to it: moving it to its suggested location (§3.7.4)
   * or to the selection, closing it, or showing its thread. */
  private async orphans(): Promise<void> {
    const editor = await this.editor();
    if (!editor) return;
    const orphans = this.store.annotations(editor.document.uri).filter((a) => a.status === "open" && isOrphaned(a));
    if (orphans.length === 0) {
      info("no annotations that could not be located");
      return;
    }
    const comments = orphans.filter((a) => a.kind === "comment");
    type Item = vscode.QuickPickItem & { a?: AnnotationView };
    const items: Item[] = orphans.map((a) => ({
      label: describe(a),
      description: authorName(a),
      detail: a.resolution?.suggested ? `Probably at line ${a.resolution.suggested.range.start.line + 1}` : undefined,
      a,
    }));
    if (comments.length > 1) {
      items.push({ label: "", kind: vscode.QuickPickItemKind.Separator });
      items.push({ label: `$(check-all) Resolve all ${comments.length} orphaned comments` });
    }
    const choice = await vscode.window.showQuickPick(items, { placeHolder: "Annotations that could not be located" });
    if (!choice) return;
    const a = choice.a;
    if (!a) {
      const verb = `Resolve All ${comments.length}`;
      if (!(await confirm(`Resolve ${comments.length} orphaned comments?`, verb))) return;
      const results = await Promise.all(
        comments.map((c) => this.annox.request("annox/setStatus", { annotation: c.id, status: "resolved" }, true)),
      );
      const failed = results.filter((r) => r === undefined).length;
      (failed ? warn : info)(`resolved ${comments.length - failed}${failed ? `; ${failed} failed` : ""}`);
      return;
    }
    const comment = a.kind === "comment";
    const verb = comment ? "Re-attach" : "Re-target";
    const move = async (range: Range) => {
      if (comment) {
        await this.annox.request("annox/reattach", { annotation: a.id, range });
      } else {
        const replacement = await vscode.window.showInputBox({
          prompt: "Replace the new text with",
          value: a.edit?.replacement ?? "",
        });
        if (replacement === undefined) return;
        await this.annox.request("annox/retarget", { annotation: a.id, range, replacement });
      }
      this.threads.reveal(a.id);
    };
    const actions: { label: string; run: () => unknown }[] = [
      { label: "$(comment-discussion) Show thread", run: () => this.threads.reveal(a.id) },
    ];
    const selection = editor.selection.isEmpty ? undefined : fromRange(editor.selection);
    const s = a.resolution?.suggested;
    if (s) {
      const range = toRange(s.range);
      editor.selection = new vscode.Selection(range.start, range.end);
      editor.revealRange(range, vscode.TextEditorRevealType.InCenterIfOutsideViewport);
      const where = `line ${range.start.line + 1} (${Math.round(s.score * 100)}% of its words)`;
      actions.push({ label: `$(pin) ${verb} to ${where}`, run: () => move(s.range) });
    }
    if (selection) actions.push({ label: `$(selection) ${verb} to the selection`, run: () => move(selection) });
    const status = comment ? "resolved" : "rejected";
    actions.push({
      label: comment ? "$(check) Resolve thread" : "$(close) Reject suggestion",
      run: () => this.annox.request("annox/setStatus", { annotation: a.id, status }),
    });
    const action = await vscode.window.showQuickPick(actions, { placeHolder: describe(a) });
    await action?.run();
  }

  /** Shows every event of an annotation (§2.5.5). */
  private async showHistory(arg: Arg): Promise<void> {
    const t = await this.target(arg, () => true, "annotation");
    if (!t) return;
    const events = await this.annox.request<HistoryEvent[]>("annox/history", { annotation: t.view.id });
    if (!events) return;
    const width = Math.max(0, ...events.map((e) => authorName(e).length));
    const actions = eventActions(events);
    const lines = events.map((e, i) => `${e.time ?? ""}  ${authorName(e).padEnd(width)}  ${actions[i]}`);
    await this.history.show(`History of ${describe(t.view).slice(0, 40)}`, lines.join("\n"));
  }

  /** Shows every annotation on the selection or at the cursor, closed and
   * accepted ones included, oldest first: everything said about that text. */
  private async showHere(arg: Arg): Promise<void> {
    const editor = await this.editor();
    if (!editor) return;
    const range = options(arg).range ?? fromRange(editor.selection);
    const result = await this.annox.request<{ annotations: AnnotationView[] }>("annox/annotationsAt", {
      textDocument: { uri: editor.document.uri.toString() },
      range,
    });
    if (!result) return;
    const all = result.annotations.sort((x, y) => (x.created ?? "").localeCompare(y.created ?? ""));
    if (all.length === 0) {
      info("no annotations on this text");
      return;
    }
    const where = (a: AnnotationView) => (a.at ? `Line ${a.at.start.line + 1} · ` : "");
    const sections = all.map((a) => threadMarkdown(a, this.store, `${where(a)}${a.status} ${describe(a)}`, editor.document));
    await this.history.show(`Annotations on line ${range.start.line + 1}.md`, sections.join("\n"));
  }

  // Repairs ---------------------------------------------------------------

  /** The current selection, or says to make one. */
  private selection(uri: vscode.Uri, what: string): Range | undefined {
    const editor = vscode.window.visibleTextEditors.find((e) => key(e.document.uri) === key(uri));
    if (!editor) {
      warn(`open the file and select the text to ${what}`);
      return undefined;
    }
    return fromRange(editor.selection);
  }

  /** Re-attaches an orphaned comment to the selection (§3.7.4). */
  private async reattach(arg: Arg): Promise<void> {
    const opts = options(arg);
    let t: { uri: vscode.Uri; view: AnnotationView } | undefined;
    if (isThread(arg) || arg instanceof AnnoxComment || opts.annotation) {
      t = await this.target(arg, () => true, "comment");
    } else {
      const editor = await this.editor();
      if (!editor) return;
      const orphans = this.store
        .annotations(editor.document.uri)
        .filter((a) => a.kind === "comment" && a.status === "open" && isOrphaned(a));
      if (orphans.length === 0) {
        info("no comments to re-attach");
        return;
      }
      const view = await this.pick(orphans, "Re-attach which comment to the selection?");
      t = view && { uri: editor.document.uri, view };
    }
    if (!t) return;
    const range = opts.range ?? this.selection(t.uri, "attach it to");
    if (!range) return;
    await this.annox.request("annox/reattach", { annotation: t.view.id, range });
    this.threads.reveal(t.view.id);
  }

  /** Points a stale suggestion at the selection (§4.2.1). */
  private async retarget(arg: Arg): Promise<void> {
    const opts = options(arg);
    let t: { uri: vscode.Uri; view: AnnotationView } | undefined;
    if (isThread(arg) || arg instanceof AnnoxComment || opts.annotation) {
      t = await this.target(arg, () => true, "suggestion");
    } else {
      const editor = await this.editor();
      if (!editor) return;
      const stale = this.store
        .annotations(editor.document.uri)
        .filter((a) => a.kind === "suggestion" && a.status === "open" && !a.applicable);
      if (stale.length === 0) {
        info("no stale suggestions to re-target");
        return;
      }
      const view = await this.pick(stale, "Re-target which suggestion at the selection?");
      t = view && { uri: editor.document.uri, view };
    }
    if (!t) return;
    const range = opts.range ?? this.selection(t.uri, "re-target it at");
    if (!range) return;
    const replacement =
      opts.replacement ??
      (await vscode.window.showInputBox({ prompt: "Replace the selection with", value: t.view.edit?.replacement ?? "" }));
    if (replacement === undefined) return;
    await this.annox.request("annox/retarget", { annotation: t.view.id, range, replacement });
    this.threads.reveal(t.view.id);
  }

  /** Resolves the conflicts of an annotation (§2.5.4), one field at a time. */
  private async resolveConflict(arg: Arg): Promise<void> {
    const opts = options(arg);
    let t: { uri: vscode.Uri; view: AnnotationView } | undefined;
    if (isThread(arg) || arg instanceof AnnoxComment || opts.annotation) {
      t = await this.target(arg, isConflicted, "conflicted annotation");
    } else {
      const editor = await this.editor();
      if (!editor) return;
      const conflicted = this.store.annotations(editor.document.uri).filter(isConflicted);
      if (conflicted.length === 0) {
        info("nothing to resolve");
        return;
      }
      const view = await this.pick(conflicted, "Resolve the conflicts of which annotation?");
      t = view && { uri: editor.document.uri, view };
    }
    if (!t) return;
    const a = t.view;
    const send = (field: string, value: unknown, revert?: boolean) =>
      this.annox.request("annox/resolveConflict", { annotation: a.id, field, value, revert });
    if (opts.field) {
      await send(opts.field, opts.value, opts.revert);
      return;
    }
    const fields = Object.keys(a.conflicts ?? {});
    if (fields.length === 0) {
      info("this annotation has no conflicts");
      return;
    }
    const field =
      fields.length === 1
        ? fields[0]
        : await vscode.window.showQuickPick(fields, { placeHolder: "Resolve which conflicting field?" });
    if (!field) return;
    const entries = a.conflicts?.[field] ?? [];
    const merge = { label: "$(edit) Write a merged version…", entry: undefined as ConflictEntry | undefined };
    const choices = entries.map((e) => ({
      label: field === "target" ? "(anchor)" : JSON.stringify(e.value),
      description: authorName(e),
      detail: e.time,
      entry: e as ConflictEntry | undefined,
    }));
    const choice = await vscode.window.showQuickPick(
      field === "body" ? [...choices, merge] : choices,
      { placeHolder: `Conflicting ${field}: pick the value to keep` },
    );
    if (!choice) return;
    if (!choice.entry) {
      const current = (a as unknown as Record<string, unknown>)[field];
      await this.scratch.open(`Merged ${field}`, typeof current === "string" ? current : "", "markdown", async (text) => {
        if (!(await send(field, text))) throw new Error("the conflict was not resolved");
      });
      info(`write the merged ${field} and save (Ctrl+S) to resolve the conflict`);
      return;
    }
    let value = choice.entry.value;
    if (field === "deleted") value = value === "delete";
    if (field === "status" && value !== "accepted" && entries.some((e) => e.value === "accepted")) {
      const revert = "Revert the Accepted Edit";
      const keep = "Keep the Document As It Is";
      const c = await vscode.window.showWarningMessage(
        "The document already contains this suggestion.",
        { modal: true },
        revert,
        keep,
      );
      if (!c) return;
      if (c === revert) await this.suggesting.flush(t.uri);
      await send(field, value, c === revert);
      return;
    }
    await send(field, value);
  }
}
