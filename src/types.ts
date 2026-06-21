export type View =
  | "today"
  | "topics"
  | "events"
  | "digest"
  | "saved"
  | "sources"
  | "jobs"
  | "settings";

export interface Source {
  id: string;
  name: string;
  url: string;
  enabled: boolean;
  lastFetchedAt?: string;
  lastError?: string;
  articleCount: number;
}

export interface Article {
  id: string;
  sourceId: string;
  sourceName: string;
  canonicalUrl: string;
  titleOriginal: string;
  titleVi?: string;
  excerptOriginal?: string;
  excerptVi?: string;
  language?: string;
  publishedAt?: string;
  fetchedAt: string;
  score: number;
  saved: boolean;
  hidden: boolean;
  hasContent: boolean;
  contentOriginal?: string;
  contentVi?: string;
  topicNames: string[];
}

export interface Topic {
  id: string;
  name: string;
  color: string;
  priority: number;
  includeTerms: string[];
  excludeTerms: string[];
  articleCount: number;
}

export interface Job {
  id: string;
  kind: string;
  status: "pending" | "running" | "completed" | "failed";
  attempts: number;
  lastError?: string;
  runAfter: string;
  createdAt: string;
}

export interface Digest {
  id: string;
  title: string;
  summary: string;
  generatedAt: string;
  articleIds: string[];
}

export interface EventCluster {
  id: string;
  title: string;
  summary?: string;
  startedAt: string;
  articleIds: string[];
  sourceNames: string[];
}

export interface AppSettings {
  refreshMinutes: number;
  digestHour: number;
  timezone: string;
  translationProvider: string;
  translationModel: string;
  embeddingProvider: string;
  embeddingModel: string;
  summaryProvider: string;
  summaryModel: string;
  ollamaBaseUrl: string;
  launchAtLogin: boolean;
  closeToTray: boolean;
  monthlyTokenLimit: number;
}

export interface Dashboard {
  articles: Article[];
  sources: Source[];
  topics: Topic[];
  jobs: Job[];
  latestDigest?: Digest;
  clusters: EventCluster[];
  settings: AppSettings;
  stats: {
    unread: number;
    saved: number;
    sourcesWithErrors: number;
    tokensThisMonth: number;
  };
}

export interface AddSourceInput {
  name: string;
  url: string;
}

export interface SaveTopicInput {
  id?: string;
  name: string;
  color: string;
  priority: number;
  includeTerms: string[];
  excludeTerms: string[];
}

export interface AiSettingsInput {
  provider: "openai" | "gemini" | "ollama";
  apiKey?: string;
  baseUrl?: string;
  model: string;
  purpose: "translation" | "embedding" | "summary";
}

export interface SyncSetupInput {
  backend: "webdav" | "s3";
  endpoint: string;
  bucket?: string;
  prefix?: string;
  username?: string;
  password?: string;
  region?: string;
  accessKey?: string;
  secretKey?: string;
  passphrase: string;
}
