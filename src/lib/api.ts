import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import type {
  AddSourceInput,
  AiSettingsInput,
  AppSettings,
  Article,
  Dashboard,
  SaveTopicInput,
  SyncSetupInput,
} from "../types";

const isTauri = () => "__TAURI_INTERNALS__" in window;

const demoDashboard: Dashboard = {
  articles: [],
  sources: [],
  topics: [],
  jobs: [],
  clusters: [],
  settings: {
    refreshMinutes: 15,
    digestHour: 7,
    timezone: "Asia/Ho_Chi_Minh",
    translationProvider: "ollama",
    translationModel: "qwen3:8b",
    embeddingProvider: "ollama",
    embeddingModel: "nomic-embed-text",
    summaryProvider: "ollama",
    summaryModel: "qwen3:8b",
    ollamaBaseUrl: "http://127.0.0.1:11434",
    launchAtLogin: false,
    closeToTray: true,
    monthlyTokenLimit: 2_000_000,
  },
  stats: { unread: 0, saved: 0, sourcesWithErrors: 0, tokensThisMonth: 0 },
};

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) {
    if (command === "bootstrap") return demoDashboard as T;
    throw new Error("Lệnh này chỉ hoạt động trong ứng dụng desktop.");
  }
  return invoke<T>(command, args);
}

export const api = {
  bootstrap: () => call<Dashboard>("bootstrap"),
  addSource: (input: AddSourceInput) => call<Dashboard>("add_source", { input }),
  refreshSource: (sourceId?: string) =>
    call<Dashboard>("refresh_sources", { sourceId: sourceId ?? null }),
  removeSource: (sourceId: string) => call<Dashboard>("remove_source", { sourceId }),
  saveTopic: (input: SaveTopicInput) => call<Dashboard>("save_topic", { input }),
  removeTopic: (topicId: string) => call<Dashboard>("remove_topic", { topicId }),
  interact: (articleId: string, action: "save" | "hide" | "relevant" | "irrelevant") =>
    call<Dashboard>("record_interaction", { articleId, action }),
  openArticle: (articleId: string) => call<Article>("open_article", { articleId }),
  search: (query: string) => call<Article[]>("search_articles", { query }),
  generateDigest: () => call<Dashboard>("generate_digest_now"),
  retryJob: (jobId: string) => call<Dashboard>("retry_job", { jobId }),
  saveSettings: (settings: AppSettings) => call<Dashboard>("save_settings", { settings }),
  saveAiSettings: (input: AiSettingsInput) =>
    call<boolean>("save_ai_settings", { input }),
  testAi: (purpose: "translation" | "embedding" | "summary") =>
    call<string>("test_ai_provider", { purpose }),
  syncNow: () => call<string>("sync_now"),
  configureSync: (input: SyncSetupInput) => call<string>("configure_sync", { input }),
  openExternal: async (url: string) => {
    if (isTauri()) await openUrl(url);
    else window.open(url, "_blank", "noopener,noreferrer");
  },
};
