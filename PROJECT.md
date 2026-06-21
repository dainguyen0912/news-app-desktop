# Briefly Desktop - Tài liệu dự án

## 1. Tổng quan

Briefly Desktop là ứng dụng tổng hợp tin tức cá nhân chạy độc lập trên máy tính.
Ứng dụng thu thập nhiều nguồn RSS/Atom bằng nhiều ngôn ngữ, dịch nội dung sang
tiếng Việt, tìm bài theo chủ đề quan tâm, học từ phản hồi trực tiếp và tạo bản tin
hằng ngày.

Ứng dụng không phụ thuộc vào backend của web hoặc mobile. Các thành phần sau đều
chạy trên máy người dùng:

- Thu thập và chuẩn hóa RSS.
- Trích xuất toàn văn bài viết.
- SQLite database và hàng đợi công việc.
- Tìm kiếm full-text và vector search.
- Dịch, embedding, phân loại và tóm tắt bằng AI.
- Xếp hạng theo chủ đề và gom cụm sự kiện.
- Scheduler, system tray và native notification.
- Mã hóa dữ liệu trước khi đồng bộ lên cloud cá nhân.

Internet chỉ được sử dụng khi lấy RSS/trang báo, gọi AI API, truy cập cloud sync
hoặc kiểm tra cập nhật ứng dụng. Nếu dùng Ollama và không bật cloud sync, toàn bộ
AI cùng dữ liệu cá nhân có thể được xử lý cục bộ.

## 2. Mục tiêu sản phẩm

### Mục tiêu chính

1. Tổng hợp tin từ nhiều nguồn và nhiều ngôn ngữ.
2. Hiển thị tiêu đề, excerpt và toàn văn bằng tiếng Việt.
3. Lưu các chủ đề quan tâm bằng từ khóa đa ngôn ngữ.
4. Xếp hạng bài bằng keyword matching, semantic similarity và phản hồi.
5. Gom các bài cùng nói về một sự kiện để giảm nội dung lặp.
6. Tạo bản tin tiếng Việt mỗi sáng và dẫn lại đầy đủ nguồn.
7. Hoạt động nền khi cửa sổ đã đóng.
8. Cho phép sử dụng trên nhiều máy qua cloud storage mã hóa đầu cuối.

### Ngoài phạm vi hiện tại

- Không có tài khoản nhiều người dùng.
- Không có backend ứng dụng hoặc dashboard quản trị từ xa.
- Không xuất bản lại nội dung báo chí công khai.
- Không đóng gói sẵn model AI local; Ollama được cài riêng.
- Không đồng bộ API key hoặc cloud credential giữa các máy.

## 3. Kiến trúc tổng thể

```mermaid
flowchart LR
    UI["React Desktop UI"] --> IPC["Tauri Commands"]
    IPC --> DB["SQLite + FTS5 + sqlite-vec"]
    IPC --> Worker["Persistent Worker"]
    Scheduler["Local Scheduler"] --> Worker
    Tray["System Tray"] --> Worker
    Worker --> RSS["RSS / Atom / Article HTML"]
    Worker --> AI["OpenAI / Gemini / Ollama"]
    Worker --> DB
    Worker --> Sync["Encrypted WebDAV / S3"]
    DB --> UI
```

### Nguyên tắc thiết kế

- **Local-first:** SQLite trên máy là nguồn dữ liệu chính.
- **Không backend:** desktop app tự thực hiện ingestion, scheduler và AI pipeline.
- **Original-first:** luôn lưu dữ liệu gốc; bản dịch không ghi đè nội dung nguồn.
- **Idempotent jobs:** công việc có thể chạy lại mà không tạo bài trùng.
- **Explicit feedback:** thao tác lưu, ẩn, liên quan và không liên quan có trọng số
  cao hơn việc chỉ mở bài.
- **Encrypted sync:** cloud storage chỉ nhận ciphertext và metadata tối thiểu.
- **Provider isolation:** nghiệp vụ gọi qua `AiProvider`, không phụ thuộc trực tiếp
  vào một nhà cung cấp AI.

## 4. Công nghệ

| Thành phần | Công nghệ |
|---|---|
| Desktop shell | Tauri 2 |
| Frontend | React 19, TypeScript, Vite |
| Native core | Rust, Tokio |
| Database | SQLite qua rusqlite |
| Full-text search | SQLite FTS5 |
| Vector search | sqlite-vec |
| RSS parser | feed-rs |
| HTTP | reqwest + rustls |
| HTML extraction | scraper + ammonia |
| Language detection | whatlang |
| AI | OpenAI, Gemini, Ollama |
| Encryption | Argon2id + XChaCha20-Poly1305 |
| Secret storage | OS keychain qua keyring |
| Cloud sync | WebDAV hoặc S3-compatible SigV4 |
| UI icons | lucide-react |
| Frontend test | Vitest |
| Native test | Cargo test |

## 5. Cấu trúc repository

```text
news-app-desktop/
├── src/                       # React frontend
│   ├── App.tsx                # Navigation và toàn bộ màn hình chính
│   ├── main.tsx               # React entrypoint
│   ├── styles.css             # Desktop design system
│   ├── types.ts               # DTO dùng bởi UI
│   └── lib/
│       ├── api.ts             # Wrapper Tauri invoke
│       ├── text.ts            # Chuẩn hóa từ khóa
│       └── text.test.ts
├── src-tauri/
│   ├── migrations/            # SQLite schema
│   ├── capabilities/          # Tauri permission allowlist
│   ├── icons/                 # Icon cho các nền tảng
│   └── src/
│       ├── ai.rs              # AiProvider và ba adapter
│       ├── commands.rs        # IPC command surface
│       ├── db.rs              # Repository/database layer
│       ├── error.rs           # AppError
│       ├── ingestion.rs       # RSS và article extraction
│       ├── jobs.rs            # Persistent job worker
│       ├── lib.rs             # Tauri lifecycle, tray, plugins
│       ├── main.rs            # Native entrypoint
│       ├── models.rs          # Rust DTO/domain models
│       ├── scheduler.rs       # Feed, digest và sync schedule
│       ├── security.rs        # Safe HTTP, SSRF guard, hashing
│       └── sync.rs            # WebDAV/S3 và end-to-end encryption
├── scripts/                   # Release/update manifest scripts
├── .github/workflows/         # CI và release đa nền tảng
├── README.md                  # Hướng dẫn sử dụng nhanh
└── PROJECT.md                 # Tài liệu kiến trúc này
```

## 6. Frontend

Frontend giao tiếp với Rust bằng `invoke()` của Tauri. Khi chạy bằng Vite trong
trình duyệt thường, `api.ts` trả về dashboard rỗng để có thể xem layout; các hành
động native sẽ báo rằng cần chạy trong desktop app.

### Các màn hình

- **Tin hôm nay:** bài mới, thống kê, tìm kiếm và xếp hạng cá nhân.
- **Chủ đề:** từ khóa bao gồm, từ khóa loại trừ và mức ưu tiên.
- **Sự kiện:** các cụm bài có embedding gần nhau trong bảy ngày.
- **Bản tin sáng:** bản tổng hợp tiếng Việt có nguồn dẫn.
- **Đã lưu:** bài được giữ toàn văn và đưa vào cloud sync.
- **Nguồn tin:** quản lý RSS, trạng thái và lỗi fetch.
- **Tiến trình:** theo dõi persistent jobs và thử lại job lỗi.
- **Cài đặt:** lịch chạy, AI provider/model, keychain và cloud sync.

### Hành vi desktop

- `Cmd/Ctrl + K` tập trung vào tìm kiếm.
- `Escape` đóng trình đọc bài.
- Link nguồn luôn mở trong trình duyệt hệ thống.
- Đóng cửa sổ sẽ ẩn xuống tray nếu `closeToTray` được bật.
- Tray có các lệnh mở app, cập nhật nguồn và thoát hoàn toàn.

## 7. Tauri command surface

| Command | Vai trò |
|---|---|
| `bootstrap` | Tải dashboard, settings và dữ liệu ban đầu |
| `add_source` | Thêm nguồn RSS và tạo refresh job |
| `refresh_sources` | Cập nhật một hoặc toàn bộ nguồn |
| `remove_source` | Xóa nguồn cùng bài liên quan |
| `save_topic` | Tạo/cập nhật chủ đề và rematch bài |
| `remove_topic` | Soft-delete chủ đề |
| `record_interaction` | Lưu, ẩn hoặc đánh giá bài |
| `open_article` | Trích xuất và dịch toàn văn theo nhu cầu |
| `search_articles` | Tìm kiếm qua SQLite FTS5 |
| `generate_digest_now` | Tạo bản tin ngay |
| `retry_job` | Đưa job lỗi trở lại hàng đợi |
| `save_settings` | Lưu settings và cập nhật launch-at-login |
| `save_ai_settings` | Lưu provider/model và API key trong keychain |
| `test_ai_provider` | Kiểm tra provider đang cấu hình |
| `configure_sync` | Thiết lập WebDAV/S3 và master key |
| `sync_now` | Push/pull snapshot mã hóa |

Rust trả lỗi về frontend dưới dạng chuỗi thân thiện. `AppError` giữ các nhóm lỗi
database, network, input, AI, sync, keychain, I/O và serialization.

## 8. Database

Database được tạo trong app-data directory của hệ điều hành và chạy ở chế độ WAL.
Migration đầu tiên nằm tại `src-tauri/migrations/0001_init.sql`.

### Các bảng chính

| Bảng | Nội dung |
|---|---|
| `sources` | URL RSS, ETag, Last-Modified, trạng thái và lỗi cuối |
| `articles` | Metadata gốc, bản dịch, điểm, saved/hidden/read |
| `article_contents` | HTML đã sanitize, text gốc và toàn văn tiếng Việt |
| `translations` | Cache bản dịch theo source hash/provider/model |
| `topics` | Chủ đề, màu, mức ưu tiên và tombstone |
| `topic_terms` | Từ khóa include/exclude đa ngôn ngữ |
| `topic_matches` | Keyword score, semantic score và final score |
| `article_embeddings` | Vector gốc theo model/version |
| `topic_embeddings` | Vector chủ đề theo model/version |
| `event_clusters` | Cụm sự kiện trong cửa sổ thời gian gần |
| `cluster_articles` | Quan hệ bài-cụm và similarity |
| `interactions` | Phản hồi cùng device ID và hybrid logical clock |
| `digests` | Bản tin và danh sách bài nguồn |
| `jobs` | Persistent queue, retry và backoff |
| `ai_usage` | Token usage theo provider/model/purpose |
| `sync_changes` | Change log phục vụ multi-device merge |
| `sync_devices` | Danh sách thiết bị và sync cursor |
| `settings` | Cấu hình syncable và local-only |
| `article_fts` | FTS5 index cho tiêu đề, excerpt và nội dung |

### Chống trùng

- `sources.url` là duy nhất.
- `articles.canonical_url` là duy nhất.
- Tracking parameters như `utm_*`, `fbclid`, `gclid` bị loại khỏi URL.
- `content_hash` được tạo từ canonical URL, tiêu đề và excerpt.
- Translation cache dùng `article_id + field + source_hash + target_language`.

## 9. Luồng thu thập RSS

```mermaid
sequenceDiagram
    participant S as Scheduler
    participant J as Job Queue
    participant F as Safe Fetcher
    participant R as RSS Parser
    participant D as SQLite
    participant A as AI Jobs

    S->>J: enqueue refresh_source
    J->>F: GET với ETag/Last-Modified
    F-->>J: 200, 304 hoặc lỗi cô lập
    J->>R: parse RSS/Atom
    R->>D: canonicalize + insert bài mới
    D->>A: enqueue translate_metadata + embed_article
```

### Conditional fetch

- Gửi `If-None-Match` nếu nguồn đã có ETag.
- Gửi `If-Modified-Since` nếu nguồn đã có Last-Modified.
- HTTP 304 chỉ cập nhật thời điểm fetch, không parse lại feed.
- Lỗi được ghi riêng trên nguồn; một nguồn lỗi không chặn nguồn khác.

### Persistent job queue

Job có bốn trạng thái: `pending`, `running`, `completed`, `failed`.

- Job đang `running` được trả lại `pending` sau khi app khởi động lại.
- Mỗi lỗi tăng `attempts` và dùng exponential backoff theo phút.
- Sau `max_attempts`, job chuyển sang `failed`.
- Người dùng có thể thử lại job từ màn hình Tiến trình.

## 10. Trích xuất và dịch toàn văn

RSS thường chỉ có excerpt. Khi người dùng mở bài:

1. Ghi nhận interaction `open`.
2. Kiểm tra `article_contents`.
3. Nếu chưa có, tải trang nguồn bằng safe fetcher.
4. Tìm container `article`, `main`, `[role=main]` hoặc các class bài phổ biến.
5. Thu thập paragraph, heading, blockquote và list item đủ dài.
6. Sanitize HTML bằng allowlist.
7. Lưu text gốc vào SQLite/FTS.
8. Dịch nội dung theo từng chunk tối đa khoảng 6.000 ký tự.
9. Lưu bản dịch và metadata provider/model/prompt version.

Nếu dịch thất bại, nội dung gốc vẫn được lưu và một `translate_content` job được
đưa vào hàng đợi để thử lại.

## 11. AI providers

Trait chung:

```rust
trait AiProvider {
    async fn translate(...);
    async fn embed(...);
    async fn summarize(...);
    async fn classify(...);
    async fn test_connection(...);
}
```

### OpenAI

- Chat completion dùng cho dịch/tóm tắt/phân loại.
- Embeddings endpoint dùng cho vector.
- API key nằm trong OS keychain.

### Gemini

- `generateContent` dùng cho text tasks.
- `embedContent` dùng cho vector.
- API key nằm trong OS keychain.

### Ollama

- Kết nối mặc định tới `http://127.0.0.1:11434`.
- Chỉ cho phép base URL localhost.
- `/api/chat` dùng cho text và `/api/embed` dùng cho embedding.
- App không tự tải hoặc quản lý model.

### Chọn model

Mỗi mục có provider/model riêng:

- `translation_provider`, `translation_model`
- `embedding_provider`, `embedding_model`
- `summary_provider`, `summary_model`

Khi đổi embedding model, topic được xếp lịch embedding lại. Vector table được tạo
theo hash của model và số chiều để các model khác kích thước không xung đột.

### Kiểm soát chi phí

Mỗi request ghi input/output token vào `ai_usage`. Nếu tổng token tháng đạt
`monthly_token_limit`, AI pipeline dừng và job được retry thay vì tiếp tục phát
sinh chi phí. Giá trị `0` có nghĩa không giới hạn.

## 12. Cá nhân hóa

### Keyword matching

Text so khớp gồm cả bản gốc và bản dịch:

```text
title_original + excerpt_original + title_vi + excerpt_vi
```

- Mỗi include term khớp sẽ tăng điểm theo priority của topic.
- Nếu bất kỳ exclude term nào khớp, bài không được gắn topic đó.
- Sau khi sửa topic, các bài hiện có được match lại.

### Semantic matching

- Article/topic embedding được chuẩn hóa về vector đơn vị.
- sqlite-vec thực hiện KNN query.
- Khoảng cách được chuyển thành similarity.
- Topic match semantic được chấp nhận từ ngưỡng cấu hình trong code.
- Keyword score và semantic score được cộng vào `final_score`.

### Phản hồi

- `save`: lưu hoặc bỏ lưu bài.
- `hide`: loại bài khỏi danh sách chính.
- `relevant`: tăng điểm.
- `irrelevant`: giảm điểm mạnh hơn relevant.
- `open`: ghi thời điểm đọc nhưng không tự suy luận mạnh về sở thích.

## 13. Gom cụm sự kiện

Sau khi lưu article embedding, app tìm các vector gần nhất trong cùng vector table.
Nếu similarity đủ cao:

- Bài được thêm vào cluster của bài gần nhất.
- Nếu bài gần nhất chưa có cluster, app tạo cluster mới và thêm cả hai bài.
- Cluster chỉ hiển thị khi có tối thiểu hai bài.
- Màn hình Sự kiện chỉ lấy các cluster cập nhật trong bảy ngày.

Tiêu đề cluster ban đầu lấy từ bài đại diện. Bản tin AI tiếp tục nhóm và mô tả sự
khác biệt giữa các nguồn dựa trên nội dung đầu vào.

## 14. Bản tin hằng ngày

- Mặc định tạo lúc `07:00` theo `Asia/Ho_Chi_Minh`.
- Lấy tối đa 20 bài có điểm cao nhất.
- Trích xuất toàn văn cho top bài nếu chưa có.
- Ưu tiên nội dung tiếng Việt; fallback về excerpt/toàn văn gốc.
- Giới hạn tổng prompt khoảng 90.000 ký tự.
- Prompt yêu cầu nhóm sự kiện, nêu khác biệt và ghi nguồn trong ngoặc vuông.
- Native notification được gửi khi background worker tạo xong digest.

Scheduler chỉ xếp một digest cho mỗi ngày. Nếu job lỗi, persistent queue tiếp tục
retry thay vì scheduler tạo hàng loạt job trùng sau sleep/resume.

## 15. Scheduler và system tray

Scheduler thức dậy khoảng 20 giây một lần để kiểm tra công việc đến hạn:

- Feed sweep theo `refresh_minutes`, mặc định 15 phút.
- Digest theo `digest_hour` và `timezone`.
- Cloud sync mỗi 10 phút khi đã cấu hình.
- Worker xử lý tối đa một batch job trong mỗi vòng.

Khi máy sleep, app không tạo lại mọi tick bị bỏ lỡ. Sau khi máy thức hoặc app mở
lại, mỗi loại lịch chỉ được xếp một lượt bù dựa trên timestamp cuối.

## 16. Cloud sync

Cloud sync là tùy chọn và không phải backend ứng dụng. App hỗ trợ:

- WebDAV bằng `PUT`, `GET`, `PROPFIND`.
- S3-compatible storage bằng request AWS Signature Version 4.

### Dữ liệu được đồng bộ

- Nguồn RSS.
- Chủ đề và terms.
- Settings có `syncable = 1`.
- Interaction/change log.
- Bài đã lưu và toàn văn của bài đã lưu.
- Digest.

### Dữ liệu không được đồng bộ

- API key AI.
- WebDAV password hoặc S3 access/secret key.
- Ollama local configuration nhạy cảm.
- Cache toàn văn của bài không được lưu.
- SQLite database file thô.

### Mã hóa

1. App sinh master key ngẫu nhiên 256 bit.
2. Passphrase được đưa qua Argon2id để tạo wrapping key.
3. Master key được bọc bằng XChaCha20-Poly1305.
4. Mỗi snapshot có nonce riêng và được authenticated encryption.
5. Master key lưu trong OS keychain.
6. Cloud chỉ lưu key envelope và encrypted snapshot.
7. Recovery key được trả về đúng một lần khi cấu hình mới.

### Merge nhiều thiết bị

- Article immutable được nhận diện lại bằng canonical URL/content hash.
- Remote article ID được ánh xạ sang local ID trước khi áp interaction.
- Settings dùng timestamp mới hơn.
- Mutation dùng UUID, device ID và hybrid logical clock.
- Delete dùng tombstone đối với topic.
- Change đã có ID trong local log sẽ không được áp dụng lần hai.

## 17. Bảo mật

### SSRF protection

Fetcher kiểm tra trước mỗi request và redirect:

- Chỉ cho phép HTTP/HTTPS.
- Chặn localhost và `.localhost`.
- Resolve DNS và chặn private, loopback, link-local, multicast, unspecified.
- Chặn carrier-grade NAT và các dải benchmark/reserved phổ biến.
- Tối đa 5 redirect.
- Timeout connect 10 giây, toàn request 30 giây.
- Tối đa 8 MiB mỗi response.

### Tauri permissions

Capability allowlist chỉ cấp:

- Core commands mặc định.
- Mở URL ngoài.
- Notification.
- Autostart.
- Updater.
- Restart process sau update.

App không cấp shell execution hoặc filesystem access diện rộng cho frontend.

### HTML và secrets

- Article HTML được sanitize trước khi lưu/hiển thị.
- Link nguồn mở bằng browser hệ thống, không nhúng website vào app WebView.
- API key và sync credential nằm trong keychain.
- Log không được ghi OTP, API key, master key hoặc toàn văn bài.

## 18. Cài đặt phát triển

### Yêu cầu

- Node.js 22 trở lên.
- pnpm 11 trở lên.
- Rust stable.
- Tauri 2 system dependencies của hệ điều hành.
- Ollama tùy chọn nếu muốn chạy AI local.

### Cài dependency

```bash
pnpm install
```

### Chạy app

```bash
pnpm tauri dev
```

### Chỉ chạy frontend

```bash
pnpm dev
```

### Build production frontend

```bash
pnpm build
```

### Build desktop

```bash
pnpm tauri build
```

## 19. Kiểm thử

### Frontend

```bash
pnpm test
pnpm build
```

Vitest hiện kiểm tra chuẩn hóa/deduplicate từ khóa. TypeScript build kiểm tra contract
và toàn bộ JSX ở chế độ strict.

### Rust

```bash
cd src-tauri
cargo test --lib
cargo check --all-targets
```

Các test native bao phủ:

- Canonical URL và tracking parameters.
- Chặn private IP.
- Trích xuất article content.
- Persistent job chỉ được claim một lần.
- Keyword exclusion.
- sqlite-vec KNN và event clustering.
- Text chunking cho dịch.
- Scheduler timestamp behavior.
- Key envelope và snapshot authenticated encryption.

## 20. CI và phát hành

### CI

`.github/workflows/ci.yml` chạy trên macOS, Windows và Ubuntu:

- `pnpm install --frozen-lockfile`
- Frontend test và build.
- Rust unit tests.
- `cargo check --all-targets`.
- Linux cài WebKitGTK và AppIndicator dependencies.

### Release

Tag `v*` kích hoạt `.github/workflows/release.yml`:

1. Build macOS arm64/x64, Windows x64 và Linux x64.
2. Ký/notarize bằng secrets của repository.
3. Tạo Tauri updater artifacts và `.sig`.
4. Tạo `latest.json` cho bốn platform key.
5. Upload bundles và manifest lên Cloudflare R2.

Base config để local build không yêu cầu signing key. Release workflow tạo file
overlay `tauri.release.conf.json` từ secret public key và `UPDATE_BASE_URL`.

## 21. Settings mặc định

| Setting | Giá trị |
|---|---|
| Refresh interval | 15 phút |
| Digest hour | 07:00 |
| Timezone | Asia/Ho_Chi_Minh |
| Translation provider | Ollama |
| Translation model | qwen3:8b |
| Embedding provider | Ollama |
| Embedding model | nomic-embed-text |
| Summary provider | Ollama |
| Summary model | qwen3:8b |
| Ollama URL | http://127.0.0.1:11434 |
| Close to tray | Bật |
| Launch at login | Tắt |
| Monthly token limit | 2.000.000 |

Model chỉ là mặc định cấu hình; người dùng có thể thay đổi tùy model đã cài hoặc
khả dụng ở provider.

## 22. Trạng thái hiện tại

Đã có source cho toàn bộ các lớp chính: UI, SQLite, RSS, AI adapters, job queue,
semantic matching, clustering, digest, tray, scheduler, encrypted sync, CI và
release scripts.

Các xác minh đã hoàn thành trước thay đổi S3 client gần nhất:

- Frontend production build thành công.
- Frontend test thành công.
- 9 Rust unit tests thành công.
- `cargo check --all-targets` thành công.

S3 vừa được chuyển từ AWS SDK sang SigV4 client nhẹ để giảm mạnh dung lượng binary
và thời gian compile. Sau thay đổi này cần chạy lại `cargo test --lib` và
`cargo check --all-targets` trước khi coi build phát hành là đã xác minh hoàn toàn.

## 23. Hướng phát triển tiếp theo

1. Thêm fixture RSS bằng nhiều ngôn ngữ và integration test HTTP có điều kiện.
2. Thêm integration test WebDAV và S3-compatible bằng local test server.
3. Cho phép sửa topic thay vì chỉ tạo/xóa trên UI.
4. Thêm per-source extraction selector override cho trang khó đọc.
5. Tạo summary/title tốt hơn cho event cluster.
6. Thêm export/import backup mã hóa thủ công.
7. Thêm retention policy cho bài không lưu và job đã hoàn thành.
8. Hiển thị chi phí ước tính theo bảng giá provider do người dùng cấu hình.
9. Thêm installer smoke test thực tế trong release pipeline.
10. Hoàn thiện code signing secrets và kiểm thử auto-update từ R2 staging.

