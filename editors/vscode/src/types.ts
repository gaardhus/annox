// Wire types of the annox extension methods (spec §6.6.1).

export interface Position {
  line: number;
  character: number;
}

export interface Range {
  start: Position;
  end: Position;
}

export interface Author {
  id: string;
  name?: string;
}

export interface ConflictEntry {
  event: string;
  author?: Author;
  time?: string;
  value: unknown;
}

export interface Resolution {
  state: string;
  step?: number;
  range?: Range;
  /** Where an orphaned annotation probably went (§3.7.4). */
  suggested?: { range: Range; score: number };
}

/** Who reacted or approved, and when (§2.5.7). */
export interface ReactedBy {
  author?: Author;
  time?: string;
}

export interface AnnotationView {
  id: string;
  kind: "comment" | "suggestion";
  author?: Author;
  created?: string;
  body?: string | null;
  /** Who last changed the body, if anyone did (§2.5.6). */
  editedBy?: { author?: Author } | null;
  tags?: string[];
  links?: string[];
  linkedFrom?: string[];
  /** Who is expected to deal with it (§2.5.9). */
  assignees?: Author[];
  status: string;
  edit?: { replacement: string } | null;
  retargetedBy?: { author?: Author } | null;
  /** The accepted suggestion this one undoes (§4.3.4). */
  reverts?: string;
  deleted?: boolean;
  resolution?: Resolution;
  applicable?: boolean;
  local?: boolean;
  /** Whether it has changes by others the user hasn't read (§5.13). Covers
   * only this annotation, not its replies. */
  unread?: boolean;
  conflicts?: Record<string, ConflictEntry[]>;
  /** Who reacted with each emoji (§2.5.7). */
  reactions?: Record<string, ReactedBy[]>;
  /** A suggestion's approvals: its 👍 reactions, stale once it was
   * re-targeted (§4.4.2). */
  approvals?: (ReactedBy & { stale?: boolean })[];
  /** The reactions of the session's author (§6.6.1). */
  ownReactions?: string[];
  replies?: AnnotationView[];
  /** From `annox/annotationsAt`: the text it was made on. */
  quote?: string;
  /** From `annox/annotationsAt`: where its text is now; an accepted
   * suggestion's is its replacement. */
  at?: Range;
}

export interface DocumentInfo {
  documents: string[];
  conflicts: { path?: ConflictEntry[] };
  duplicates: boolean;
}

export interface AnnotationsResult {
  annotations: AnnotationView[];
  document: DocumentInfo;
}

export interface DidChangeAnnotations extends AnnotationsResult {
  textDocument: { uri: string };
}

/** The result of `annox/unread`: unread threads across the workspace. */
export interface UnreadResult {
  documents: { textDocument: { uri: string }; annotations: AnnotationView[] }[];
}

export interface Peer {
  author?: Author;
  textDocument?: { uri: string };
  range?: Range;
}

export interface HistoryEvent {
  id: string;
  annotation: string;
  type: string;
  time?: string;
  author?: Author;
  body?: string | null;
  status?: string;
  edit?: { replacement: string };
  [field: string]: unknown;
}

export type AcceptResult = { annotation: string; accepted: true } | { annotation: string; error: unknown };

/** The result of `annox/commit`. */
export interface CommitResult {
  /** The new commit, or null if nothing was committed. */
  commit: string | null;
  /** How many files were or would be committed. */
  files: number;
  /** What the events among them do, by document path. */
  documents: Record<string, { comments: number; suggestions: number; replies: number; updates: number }>;
  message: string | null;
}

/** The result of `annox/tags` and `annox/declareTag` (§5.3.1). */
export interface TagsResult {
  declared: Record<string, { description?: string }>;
  /** How many threads have each tag, declared or not. */
  used: Record<string, number>;
}

/** The result of `annox/people` and `annox/declarePerson` (§5.3.2). */
export interface PeopleResult {
  /** The declared people, by handle. */
  declared: Record<string, Author>;
  /** How many open threads are assigned to each author id. */
  assigned: Record<string, number>;
  /** The session's author: who "me" is. */
  author?: Author;
}

/** The result of `annox/related`: the threads linked to one (§2.5.8). A
 * thread that isn't available has only its id. */
export interface RelatedResult {
  annotations: { id: string; textDocument?: { uri: string }; annotation?: AnnotationView }[];
}

/** A workspace symbol (§6.5.5), which names its annotation in `data`. */
export interface AnnotationSymbol {
  name: string;
  location: { uri: string; range: Range };
  data?: { annotation?: string };
}

/** Published views, or additional drafts that need explicit consent (§5.11). */
export type PublishResult = AnnotationView[] | { required: { path: string; annotation: AnnotationView }[] };
