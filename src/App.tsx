import {
  Archive,
  BookOpen,
  Bookmark,
  CheckCircle2,
  ChevronRight,
  CircleAlert,
  Clock3,
  Cloud,
  Command,
  Database,
  ExternalLink,
  Rss as Feed,
  FolderHeart,
  LoaderCircle,
  Menu,
  Newspaper,
  Plus,
  RefreshCw,
  Search,
  Settings,
  Sparkles,
  Tags,
  X,
} from "lucide-react";
import { FormEvent, useCallback, useEffect, useMemo, useState } from "react";
import { api } from "./lib/api";
import { parseTerms } from "./lib/text";
import type {
  AddSourceInput,
  AppSettings,
  Article,
  Dashboard,
  SaveTopicInput,
  SyncSetupInput,
  View,
} from "./types";

const nav: Array<{ id: View; label: string; icon: typeof Newspaper }> = [
  { id: "today", label: "Tin hôm nay", icon: Newspaper },
  { id: "topics", label: "Chủ đề", icon: Tags },
  { id: "events", label: "Sự kiện", icon: BookOpen },
  { id: "digest", label: "Bản tin sáng", icon: Sparkles },
  { id: "saved", label: "Đã lưu", icon: FolderHeart },
  { id: "sources", label: "Nguồn tin", icon: Feed },
  { id: "jobs", label: "Tiến trình", icon: Database },
  { id: "settings", label: "Cài đặt", icon: Settings },
];

const initialSource: AddSourceInput = { name: "", url: "" };
const initialTopic: SaveTopicInput = {
  name: "",
  color: "#d1664b",
  priority: 3,
  includeTerms: [],
  excludeTerms: [],
};

function displayDate(value?: string) {
  if (!value) return "Không rõ thời gian";
  return new Intl.DateTimeFormat("vi-VN", {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(new Date(value));
}

function App() {
  const [dashboard, setDashboard] = useState<Dashboard>();
  const [view, setView] = useState<View>("today");
  const [selectedArticle, setSelectedArticle] = useState<Article>();
  const [query, setQuery] = useState("");
  const [searchResults, setSearchResults] = useState<Article[]>();
  const [sourceDraft, setSourceDraft] = useState(initialSource);
  const [topicDraft, setTopicDraft] = useState(initialTopic);
  const [topicIncludeText, setTopicIncludeText] = useState("");
  const [topicExcludeText, setTopicExcludeText] = useState("");
  const [showSourceForm, setShowSourceForm] = useState(false);
  const [showTopicForm, setShowTopicForm] = useState(false);
  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [busy, setBusy] = useState<string>();
  const [notice, setNotice] = useState<string>();
  const [error, setError] = useState<string>();

  const load = useCallback(async () => {
    try {
      setError(undefined);
      setDashboard(await api.bootstrap());
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    const handler = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        document.querySelector<HTMLInputElement>("#global-search")?.focus();
      }
      if (event.key === "Escape") setSelectedArticle(undefined);
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, []);

  const run = async (key: string, operation: () => Promise<Dashboard>, message?: string) => {
    setBusy(key);
    setError(undefined);
    try {
      setDashboard(await operation());
      if (message) setNotice(message);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(undefined);
    }
  };

  const submitSource = async (event: FormEvent) => {
    event.preventDefault();
    await run("source", () => api.addSource(sourceDraft), "Đã thêm nguồn và xếp lịch cập nhật.");
    setSourceDraft(initialSource);
    setShowSourceForm(false);
  };

  const submitTopic = async (event: FormEvent) => {
    event.preventDefault();
    await run("topic", () => api.saveTopic({ ...topicDraft, includeTerms: parseTerms(topicIncludeText), excludeTerms: parseTerms(topicExcludeText) }), "Đã lưu chủ đề quan tâm.");
    setTopicDraft(initialTopic);
    setTopicIncludeText("");
    setTopicExcludeText("");
    setShowTopicForm(false);
  };

  const submitSearch = async (event: FormEvent) => {
    event.preventDefault();
    if (!query.trim()) {
      setSearchResults(undefined);
      return;
    }
    setBusy("search");
    try {
      setSearchResults(await api.search(query));
      setView("today");
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(undefined);
    }
  };

  const openArticle = async (article: Article) => {
    setSelectedArticle(article);
    setBusy(`article-${article.id}`);
    try {
      setSelectedArticle(await api.openArticle(article.id));
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setBusy(undefined);
    }
  };

  if (!dashboard) {
    return (
      <main className="loading-screen">
        <div className="brand-mark">B</div>
        <LoaderCircle className="spin" size={22} />
        <p>Đang mở kho tin cục bộ...</p>
        {error && <p className="error-text">{error}</p>}
      </main>
    );
  }

  const articles = searchResults ?? dashboard.articles;

  return (
    <div className={`app-shell ${sidebarOpen ? "" : "sidebar-collapsed"}`}>
      <aside className="sidebar">
        <div className="brand">
          <div className="brand-mark">B</div>
          <div>
            <strong>Briefly</strong>
            <span>News, made yours.</span>
          </div>
        </div>

        <nav>
          {nav.map(({ id, label, icon: Icon }) => (
            <button
              className={view === id ? "active" : ""}
              key={id}
              onClick={() => {
                setView(id);
                setSearchResults(undefined);
              }}
            >
              <Icon size={18} strokeWidth={1.8} />
              <span>{label}</span>
              {id === "saved" && dashboard.stats.saved > 0 && (
                <em>{dashboard.stats.saved}</em>
              )}
              {id === "jobs" && dashboard.jobs.some((job) => job.status === "failed") && (
                <i className="status-dot" />
              )}
            </button>
          ))}
        </nav>

        <div className="sidebar-footer">
          <div className="local-badge"><Database size={14} /> Local-first</div>
          <p>Dữ liệu tin nằm trên thiết bị này.</p>
        </div>
      </aside>

      <main className="workspace">
        <header className="topbar">
          <button className="icon-button" onClick={() => setSidebarOpen((open) => !open)}>
            <Menu size={19} />
          </button>
          <form className="search-box" onSubmit={submitSearch}>
            {busy === "search" ? <LoaderCircle className="spin" size={17} /> : <Search size={17} />}
            <input
              id="global-search"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder="Tìm bài, chủ đề hoặc nguồn..."
            />
            <kbd><Command size={11} /> K</kbd>
          </form>
          <button
            className="secondary-button"
            disabled={Boolean(busy)}
            onClick={() => run("refresh", () => api.refreshSource(), "Đã cập nhật các nguồn tin.")}
          >
            <RefreshCw className={busy === "refresh" ? "spin" : ""} size={16} />
            Cập nhật
          </button>
        </header>

        {(notice || error) && (
          <div className={`toast ${error ? "toast-error" : ""}`}>
            {error ? <CircleAlert size={17} /> : <CheckCircle2 size={17} />}
            <span>{error ?? notice}</span>
            <button onClick={() => { setNotice(undefined); setError(undefined); }}><X size={15} /></button>
          </div>
        )}

        <section className="content">
          {view === "today" && (
            <TodayView
              dashboard={dashboard}
              articles={articles}
              searching={Boolean(searchResults)}
              query={query}
              onClearSearch={() => { setSearchResults(undefined); setQuery(""); }}
              onOpen={openArticle}
              onInteract={(articleId, action) =>
                run(`interaction-${articleId}`, () => api.interact(articleId, action))
              }
            />
          )}
          {view === "topics" && (
            <TopicsView
              dashboard={dashboard}
              onAdd={() => setShowTopicForm(true)}
              onRemove={(topicId) => run("topic-remove", () => api.removeTopic(topicId))}
            />
          )}
          {view === "events" && <EventsView dashboard={dashboard} onOpen={(id) => { const article=dashboard.articles.find((item)=>item.id===id); if(article) void openArticle(article); }} />}
          {view === "digest" && (
            <DigestView
              dashboard={dashboard}
              busy={busy === "digest"}
              onGenerate={() => run("digest", api.generateDigest, "Đã tạo bản tin mới.")}
            />
          )}
          {view === "saved" && (
            <ArticleGrid
              title="Bài đã lưu"
              description="Toàn văn của những bài này được giữ lại và có thể đồng bộ mã hóa."
              articles={dashboard.articles.filter((article) => article.saved)}
              onOpen={openArticle}
              onInteract={(articleId, action) =>
                run(`interaction-${articleId}`, () => api.interact(articleId, action))
              }
            />
          )}
          {view === "sources" && (
            <SourcesView
              dashboard={dashboard}
              onAdd={() => setShowSourceForm(true)}
              onRefresh={(sourceId) => run(`source-${sourceId}`, () => api.refreshSource(sourceId))}
              onRemove={(sourceId) => run("source-remove", () => api.removeSource(sourceId))}
            />
          )}
          {view === "jobs" && (
            <JobsView
              dashboard={dashboard}
              onRetry={(jobId) => run(`job-${jobId}`, () => api.retryJob(jobId))}
            />
          )}
          {view === "settings" && (
            <SettingsView
              settings={dashboard.settings}
              onSave={(settings) => run("settings", () => api.saveSettings(settings), "Đã lưu cài đặt.")}
              onNotice={setNotice}
              onError={setError}
            />
          )}
        </section>
      </main>

      {selectedArticle && (
        <Reader
          article={selectedArticle}
          loading={busy === `article-${selectedArticle.id}`}
          onClose={() => setSelectedArticle(undefined)}
          onExternal={() => api.openExternal(selectedArticle.canonicalUrl)}
        />
      )}

      {showSourceForm && (
        <Modal title="Thêm nguồn RSS" onClose={() => setShowSourceForm(false)}>
          <form className="stack-form" onSubmit={submitSource}>
            <label>Tên nguồn<input required value={sourceDraft.name} onChange={(e) => setSourceDraft({ ...sourceDraft, name: e.target.value })} placeholder="BBC World" /></label>
            <label>RSS URL<input required type="url" value={sourceDraft.url} onChange={(e) => setSourceDraft({ ...sourceDraft, url: e.target.value })} placeholder="https://example.com/feed.xml" /></label>
            <button className="primary-button" disabled={busy === "source"}>Thêm và cập nhật</button>
          </form>
        </Modal>
      )}

      {showTopicForm && (
        <Modal title="Chủ đề mới" onClose={() => setShowTopicForm(false)}>
          <form className="stack-form" onSubmit={submitTopic}>
            <label>Tên chủ đề<input required value={topicDraft.name} onChange={(e) => setTopicDraft({ ...topicDraft, name: e.target.value })} placeholder="Trí tuệ nhân tạo" /></label>
            <label>Từ khóa, cách nhau bằng dấu phẩy<input value={topicIncludeText} onChange={(e) => setTopicIncludeText(e.target.value)} placeholder="AI, artificial intelligence, machine learning" /></label>
            <label>Từ khóa loại trừ<input value={topicExcludeText} onChange={(e) => setTopicExcludeText(e.target.value)} placeholder="AI art, game AI" /></label>
            <label>Ưu tiên<input type="range" min="1" max="5" value={topicDraft.priority} onChange={(e) => setTopicDraft({ ...topicDraft, priority: Number(e.target.value) })} /></label>
            <button className="primary-button" disabled={busy === "topic"}>Lưu chủ đề</button>
          </form>
        </Modal>
      )}
    </div>
  );
}

function TodayView({ dashboard, articles, searching, query, onClearSearch, onOpen, onInteract }: {
  dashboard: Dashboard;
  articles: Article[];
  searching: boolean;
  query: string;
  onClearSearch: () => void;
  onOpen: (article: Article) => void;
  onInteract: (id: string, action: "save" | "hide" | "relevant" | "irrelevant") => void;
}) {
  return (
    <>
      <div className="page-heading">
        <div>
          <span className="eyebrow">{searching ? "Kết quả tìm kiếm" : "Thứ sáu · Tin mới nhất"}</span>
          <h1>{searching ? `“${query}”` : "Chào buổi sáng"}</h1>
          <p>{searching ? `${articles.length} bài phù hợp trong kho tin cục bộ.` : "Những gì đáng chú ý, bằng tiếng Việt và theo chủ đề của bạn."}</p>
        </div>
        {searching && <button className="text-button" onClick={onClearSearch}>Xóa tìm kiếm</button>}
      </div>
      {!searching && (
        <div className="stat-row">
          <Stat icon={Newspaper} value={dashboard.stats.unread} label="Bài mới" />
          <Stat icon={Bookmark} value={dashboard.stats.saved} label="Đã lưu" />
          <Stat icon={Feed} value={dashboard.sources.length} label="Nguồn đang theo dõi" />
          <Stat icon={Sparkles} value={dashboard.topics.length} label="Chủ đề quan tâm" />
        </div>
      )}
      <ArticleGrid
        title={searching ? "Tìm thấy" : "Dành cho bạn"}
        description={!searching ? "Xếp hạng từ chủ đề, độ mới và phản hồi của bạn." : undefined}
        articles={articles}
        onOpen={onOpen}
        onInteract={onInteract}
      />
    </>
  );
}

function Stat({ icon: Icon, value, label }: { icon: typeof Newspaper; value: number; label: string }) {
  return <div className="stat"><Icon size={18} /><strong>{value}</strong><span>{label}</span></div>;
}

function ArticleGrid({ title, description, articles, onOpen, onInteract }: {
  title: string;
  description?: string;
  articles: Article[];
  onOpen: (article: Article) => void;
  onInteract: (id: string, action: "save" | "hide" | "relevant" | "irrelevant") => void;
}) {
  return (
    <section className="article-section">
      <div className="section-heading"><div><h2>{title}</h2>{description && <p>{description}</p>}</div><span>{articles.length} bài</span></div>
      {articles.length === 0 ? (
        <Empty icon={Newspaper} title="Chưa có bài viết" text="Thêm một nguồn RSS rồi nhấn Cập nhật để bắt đầu." />
      ) : (
        <div className="article-list">
          {articles.map((article) => (
            <article className="article-card" key={article.id}>
              <button className="article-main" onClick={() => onOpen(article)}>
                <div className="article-meta">
                  <span>{article.sourceName}</span><i />
                  <span>{displayDate(article.publishedAt ?? article.fetchedAt)}</span>
                  {article.language && <b>{article.language.toUpperCase()}</b>}
                </div>
                <h3>{article.titleVi || article.titleOriginal}</h3>
                <p>{article.excerptVi || article.excerptOriginal || "Mở bài để trích xuất và dịch toàn văn."}</p>
                <div className="topic-chips">{article.topicNames.map((topic) => <span key={topic}>{topic}</span>)}</div>
              </button>
              <div className="article-actions">
                <button className={article.saved ? "selected" : ""} title="Lưu bài" onClick={() => onInteract(article.id, "save")}><Bookmark size={17} fill={article.saved ? "currentColor" : "none"} /></button>
                <button title="Ẩn bài" onClick={() => onInteract(article.id, "hide")}><Archive size={17} /></button>
                <button title="Mở bài" onClick={() => onOpen(article)}><ChevronRight size={18} /></button>
              </div>
            </article>
          ))}
        </div>
      )}
    </section>
  );
}

function TopicsView({ dashboard, onAdd, onRemove }: { dashboard: Dashboard; onAdd: () => void; onRemove: (id: string) => void }) {
  return <><PageHeading eyebrow="Cá nhân hóa" title="Chủ đề quan tâm" text="Từ khóa đa ngôn ngữ và phản hồi trực tiếp quyết định bài nào được ưu tiên." action={<button className="primary-button" onClick={onAdd}><Plus size={16} /> Thêm chủ đề</button>} />
    {dashboard.topics.length === 0 ? <Empty icon={Tags} title="Chưa có chủ đề" text="Tạo chủ đề đầu tiên để app bắt đầu xếp hạng tin theo sở thích." /> : <div className="topic-grid">{dashboard.topics.map((topic) => <article className="topic-card" key={topic.id} style={{ "--topic-color": topic.color } as React.CSSProperties}><div className="topic-accent"/><span className="topic-priority">Ưu tiên {topic.priority}/5</span><h3>{topic.name}</h3><p>{topic.articleCount} bài phù hợp</p><div className="topic-chips">{topic.includeTerms.map((term) => <span key={term}>{term}</span>)}</div>{topic.excludeTerms.length > 0 && <small>Loại trừ: {topic.excludeTerms.join(", ")}</small>}<button className="text-button danger" onClick={() => onRemove(topic.id)}>Xóa chủ đề</button></article>)}</div>}
  </>;
}

function EventsView({dashboard,onOpen}:{dashboard:Dashboard;onOpen:(id:string)=>void}) {
  return <><PageHeading eyebrow="Semantic clustering" title="Sự kiện đang diễn ra" text="Các bài có vector gần nhau được gom trong cửa sổ bảy ngày, nhưng vẫn giữ nguyên từng nguồn." />{dashboard.clusters.length===0?<Empty icon={BookOpen} title="Chưa có cụm sự kiện" text="Cụm sẽ xuất hiện sau khi có ít nhất hai bài tương đồng được embedding."/>:<div className="event-grid">{dashboard.clusters.map((cluster)=><article className="event-card" key={cluster.id}><span>{displayDate(cluster.startedAt)}</span><h3>{cluster.title}</h3><p>{cluster.summary||`${cluster.articleIds.length} bài đang cùng đưa tin về sự kiện này.`}</p><div className="topic-chips">{cluster.sourceNames.map((source)=><span key={source}>{source}</span>)}</div><button className="text-button" onClick={()=>onOpen(cluster.articleIds[0])}>Mở bài đại diện <ChevronRight size={14}/></button></article>)}</div>}</>;
}

function DigestView({ dashboard, busy, onGenerate }: { dashboard: Dashboard; busy: boolean; onGenerate: () => void }) {
  const digest = dashboard.latestDigest;
  return <><PageHeading eyebrow="07:00 · Asia/Ho_Chi_Minh" title="Bản tin sáng" text="Tối đa 20 bài nổi bật được gom sự kiện và tóm tắt có dẫn nguồn." action={<button className="primary-button" disabled={busy} onClick={onGenerate}>{busy ? <LoaderCircle className="spin" size={16}/> : <Sparkles size={16}/>} Tạo ngay</button>} />
    {!digest ? <Empty icon={Sparkles} title="Chưa có bản tin" text="Bản tin sẽ được tạo tự động lúc 07:00, hoặc bạn có thể tạo ngay." /> : <article className="digest-sheet"><div className="digest-date">{displayDate(digest.generatedAt)}</div><h2>{digest.title}</h2><div className="digest-rule"/><p>{digest.summary}</p><footer>{digest.articleIds.length} bài đã được sử dụng để tổng hợp</footer></article>}
  </>;
}

function SourcesView({ dashboard, onAdd, onRefresh, onRemove }: { dashboard: Dashboard; onAdd: () => void; onRefresh: (id: string) => void; onRemove: (id: string) => void }) {
  return <><PageHeading eyebrow="RSS-first" title="Nguồn tin" text="Nguồn được cập nhật có điều kiện mỗi 15 phút và cô lập lỗi theo từng feed." action={<button className="primary-button" onClick={onAdd}><Plus size={16}/> Thêm nguồn</button>} />
    {dashboard.sources.length === 0 ? <Empty icon={Feed} title="Chưa có nguồn RSS" text="Thêm feed đầu tiên; app sẽ tự phát hiện ngôn ngữ và chống trùng bài." /> : <div className="table-card"><table><thead><tr><th>Nguồn</th><th>Bài</th><th>Lần cuối</th><th>Trạng thái</th><th/></tr></thead><tbody>{dashboard.sources.map((source) => <tr key={source.id}><td><strong>{source.name}</strong><small>{source.url}</small></td><td>{source.articleCount}</td><td>{displayDate(source.lastFetchedAt)}</td><td>{source.lastError ? <span className="bad-status"><CircleAlert size={14}/> Lỗi</span> : <span className="good-status"><CheckCircle2 size={14}/> Tốt</span>}</td><td className="row-actions"><button onClick={() => onRefresh(source.id)}><RefreshCw size={15}/></button><button onClick={() => onRemove(source.id)}><X size={15}/></button></td></tr>)}</tbody></table></div>}
  </>;
}

function JobsView({ dashboard, onRetry }: { dashboard: Dashboard; onRetry: (id: string) => void }) {
  return <><PageHeading eyebrow="Persistent queue" title="Tiến trình nền" text="Dịch, embedding, trích xuất và đồng bộ đều có retry với backoff." />
    {dashboard.jobs.length === 0 ? <Empty icon={CheckCircle2} title="Hàng đợi đang trống" text="Không có tiến trình đang chờ hoặc bị lỗi." /> : <div className="job-list">{dashboard.jobs.map((job) => <article key={job.id}><div className={`job-icon ${job.status}`}>{job.status === "failed" ? <CircleAlert/> : job.status === "completed" ? <CheckCircle2/> : <Clock3/>}</div><div><strong>{job.kind}</strong><p>{job.lastError || `Thử lần ${job.attempts + 1} · ${displayDate(job.runAfter)}`}</p></div><span className={`job-state ${job.status}`}>{job.status}</span>{job.status === "failed" && <button className="text-button" onClick={() => onRetry(job.id)}>Thử lại</button>}</article>)}</div>}
  </>;
}

function SettingsView({ settings, onSave, onNotice, onError }: { settings: AppSettings; onSave: (settings: AppSettings) => void; onNotice: (value: string) => void; onError: (value: string) => void }) {
  const [draft, setDraft] = useState(settings);
  const [apiKeys, setApiKeys] = useState<Record<string, string>>({});
  const [syncDraft, setSyncDraft] = useState<SyncSetupInput>({ backend: "webdav", endpoint: "", prefix: "briefly", passphrase: "", region: "us-east-1" });
  const providers = ["ollama", "openai", "gemini"];

  const saveProvider = async (purpose: "translation" | "embedding" | "summary") => {
    const provider = draft[`${purpose}Provider` as keyof AppSettings] as "openai" | "gemini" | "ollama";
    const model = draft[`${purpose}Model` as keyof AppSettings] as string;
    try {
      await api.saveAiSettings({ provider, model, purpose, apiKey: apiKeys[provider], baseUrl: provider === "ollama" ? draft.ollamaBaseUrl : undefined });
      onNotice(`Đã lưu cấu hình ${purpose}.`);
    } catch (cause) { onError(cause instanceof Error ? cause.message : String(cause)); }
  };

  const configureSync = async () => {
    try {
      const result = await api.configureSync(syncDraft);
      const recovery = result.split("recovery key: ")[1];
      onNotice(recovery ? `Sync đã sẵn sàng. Hãy lưu recovery key: ${recovery}` : result);
      setSyncDraft({ ...syncDraft, password: "", secretKey: "", passphrase: "" });
    } catch (cause) { onError(cause instanceof Error ? cause.message : String(cause)); }
  };

  return <><PageHeading eyebrow="Local-first" title="Cài đặt" text="Khóa API nằm trong keychain hệ điều hành và không được đưa vào database hoặc cloud sync." />
    <div className="settings-grid">
      <section className="settings-card"><h3><Clock3 size={18}/> Lịch nền</h3><label>Chu kỳ cập nhật (phút)<input type="number" min="5" value={draft.refreshMinutes} onChange={(e) => setDraft({...draft, refreshMinutes: Number(e.target.value)})}/></label><label>Giờ tạo bản tin<input type="number" min="0" max="23" value={draft.digestHour} onChange={(e) => setDraft({...draft, digestHour: Number(e.target.value)})}/></label><label>Múi giờ<input value={draft.timezone} onChange={(e)=>setDraft({...draft,timezone:e.target.value})}/></label><label>Giới hạn token mỗi tháng<input type="number" min="0" value={draft.monthlyTokenLimit} onChange={(e)=>setDraft({...draft,monthlyTokenLimit:Number(e.target.value)})}/></label><label className="toggle"><input type="checkbox" checked={draft.closeToTray} onChange={(e) => setDraft({...draft, closeToTray: e.target.checked})}/><span/> Tiếp tục chạy khi đóng cửa sổ</label><label className="toggle"><input type="checkbox" checked={draft.launchAtLogin} onChange={(e)=>setDraft({...draft,launchAtLogin:e.target.checked})}/><span/> Khởi động cùng hệ điều hành</label></section>
      <section className="settings-card"><h3><Sparkles size={18}/> Mô hình AI</h3>{(["translation", "embedding", "summary"] as const).map((purpose) => <div className="provider-row" key={purpose}><strong>{purpose}</strong><select value={String(draft[`${purpose}Provider`])} onChange={(e) => setDraft({...draft, [`${purpose}Provider`]: e.target.value})}>{providers.map((provider) => <option key={provider}>{provider}</option>)}</select><input value={String(draft[`${purpose}Model`])} onChange={(e) => setDraft({...draft, [`${purpose}Model`]: e.target.value})} placeholder="Model"/><button onClick={() => void saveProvider(purpose)}>Lưu</button></div>)}</section>
      <section className="settings-card"><h3><Cloud size={18}/> Credentials</h3><label>OpenAI API key<input type="password" value={apiKeys.openai ?? ""} onChange={(e) => setApiKeys({...apiKeys, openai: e.target.value})} placeholder="Được lưu trong keychain"/></label><label>Gemini API key<input type="password" value={apiKeys.gemini ?? ""} onChange={(e) => setApiKeys({...apiKeys, gemini: e.target.value})} placeholder="Được lưu trong keychain"/></label><label>Ollama URL<input value={draft.ollamaBaseUrl} onChange={(e) => setDraft({...draft, ollamaBaseUrl: e.target.value})}/></label></section>
      <section className="settings-card sync-card"><h3><Database size={18}/> Cloud sync mã hóa</h3><div className="provider-row sync-type"><strong>Backend</strong><select value={syncDraft.backend} onChange={(e) => setSyncDraft({...syncDraft, backend:e.target.value as "webdav"|"s3"})}><option value="webdav">WebDAV</option><option value="s3">S3 compatible</option></select></div><label>Endpoint<input type="url" value={syncDraft.endpoint} onChange={(e) => setSyncDraft({...syncDraft,endpoint:e.target.value})} placeholder={syncDraft.backend==="webdav"?"https://cloud.example.com/dav/files/user":"https://s3.example.com"}/></label>{syncDraft.backend==="webdav"?<><label>Username<input value={syncDraft.username??""} onChange={(e)=>setSyncDraft({...syncDraft,username:e.target.value})}/></label><label>Password<input type="password" value={syncDraft.password??""} onChange={(e)=>setSyncDraft({...syncDraft,password:e.target.value})}/></label></>:<><label>Bucket<input value={syncDraft.bucket??""} onChange={(e)=>setSyncDraft({...syncDraft,bucket:e.target.value})}/></label><label>Access key<input value={syncDraft.accessKey??""} onChange={(e)=>setSyncDraft({...syncDraft,accessKey:e.target.value})}/></label><label>Secret key<input type="password" value={syncDraft.secretKey??""} onChange={(e)=>setSyncDraft({...syncDraft,secretKey:e.target.value})}/></label></>}<label>Passphrase mã hóa<input type="password" minLength={12} value={syncDraft.passphrase} onChange={(e)=>setSyncDraft({...syncDraft,passphrase:e.target.value})} placeholder="Ít nhất 12 ký tự"/></label><div className="button-row"><button className="primary-button" disabled={!syncDraft.endpoint||syncDraft.passphrase.length<12} onClick={() => void configureSync()}>Thiết lập sync</button><button className="secondary-button" onClick={async () => { try { onNotice(await api.syncNow()); } catch (cause) { onError(cause instanceof Error ? cause.message : String(cause)); } }}><RefreshCw size={15}/> Sync now</button></div></section>
    </div><div className="settings-save"><button className="primary-button" onClick={() => onSave(draft)}>Lưu cài đặt chung</button></div>
  </>;
}

function Reader({ article, loading, onClose, onExternal }: { article: Article; loading: boolean; onClose: () => void; onExternal: () => void }) {
  const [translated, setTranslated] = useState(true);
  const content = translated ? article.contentVi : article.contentOriginal;
  return <div className="reader-backdrop"><aside className="reader"><header><button className="icon-button" onClick={onClose}><X size={19}/></button><div className="language-toggle"><button className={translated ? "active" : ""} onClick={() => setTranslated(true)}>Tiếng Việt</button><button className={!translated ? "active" : ""} onClick={() => setTranslated(false)}>Bản gốc</button></div><button className="secondary-button" onClick={onExternal}><ExternalLink size={15}/> Nguồn</button></header><div className="reader-body"><div className="article-meta"><span>{article.sourceName}</span><i/><span>{displayDate(article.publishedAt)}</span></div><h1>{translated ? article.titleVi || article.titleOriginal : article.titleOriginal}</h1>{loading ? <div className="extracting"><LoaderCircle className="spin"/><strong>Đang trích xuất và dịch toàn văn...</strong><p>Quá trình này chỉ diễn ra ở lần mở đầu tiên.</p></div> : <div className="prose">{content ? content.split("\n").filter(Boolean).map((paragraph, index) => <p key={index}>{paragraph}</p>) : <p>{translated ? article.excerptVi : article.excerptOriginal}</p>}</div>}</div></aside></div>;
}

function PageHeading({ eyebrow, title, text, action }: { eyebrow: string; title: string; text: string; action?: React.ReactNode }) {
  return <div className="page-heading"><div><span className="eyebrow">{eyebrow}</span><h1>{title}</h1><p>{text}</p></div>{action}</div>;
}

function Empty({ icon: Icon, title, text }: { icon: typeof Newspaper; title: string; text: string }) {
  return <div className="empty-state"><div><Icon size={27}/></div><h3>{title}</h3><p>{text}</p></div>;
}

function Modal({ title, onClose, children }: { title: string; onClose: () => void; children: React.ReactNode }) {
  return <div className="modal-backdrop" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}><div className="modal"><header><h2>{title}</h2><button className="icon-button" onClick={onClose}><X size={18}/></button></header>{children}</div></div>;
}

export default App;
