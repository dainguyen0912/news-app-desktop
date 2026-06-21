# Briefly Desktop

Briefly là ứng dụng tổng hợp tin cá nhân, chạy độc lập trên desktop. RSS, database,
scheduler, dịch, embedding, xếp hạng và tạo bản tin đều chạy trên máy. Không có
backend ứng dụng.

## Tính năng

- Thu thập RSS/Atom có ETag, `Last-Modified`, chống trùng và hàng đợi retry.
- Dịch tiêu đề/excerpt sang tiếng Việt; trích xuất và dịch toàn văn khi mở.
- OpenAI, Gemini hoặc Ollama cho dịch, embedding và tóm tắt.
- Chủ đề đa ngôn ngữ, từ khóa loại trừ, phản hồi và semantic matching bằng
  SQLite FTS5 + sqlite-vec.
- Gom bài tương đồng thành sự kiện và tạo bản tin 07:00.
- Chạy nền trong system tray, launch-at-login và native notification.
- Đồng bộ đầu cuối qua WebDAV hoặc S3; cloud chỉ nhìn thấy ciphertext.

## Chạy development

Yêu cầu: Node.js 22+, pnpm 11+, Rust stable và system dependencies của Tauri 2.

```bash
pnpm install
pnpm tauri dev
```

Frontend độc lập có thể xem bằng `pnpm dev`; các thao tác native chỉ hoạt động
trong cửa sổ Tauri.

## Cấu hình lần đầu

1. Mở **Cài đặt** và chọn provider/model cho từng mục dịch, embedding, tóm tắt.
2. Với Ollama, cài Ollama riêng và tải model chat cùng model embedding.
3. Với OpenAI/Gemini, nhập API key. Key chỉ được lưu trong keychain hệ điều hành.
4. Thêm nguồn RSS và chủ đề quan tâm, sau đó nhấn **Cập nhật**.
5. Cloud sync là tùy chọn. Khi thiết lập lần đầu, lưu recovery key ở nơi an toàn.

Database nằm trong app-data của hệ điều hành. Đóng cửa sổ chỉ ẩn app xuống tray;
chọn **Thoát hoàn toàn** trong tray để dừng scheduler.

## Kiểm thử

```bash
pnpm test
pnpm build
cd src-tauri
cargo test --lib
cargo check --all-targets
```

## Bảo mật

- Fetcher chỉ cho HTTP(S), chặn loopback/private/link-local, tối đa 5 redirect và
  8 MiB mỗi response.
- HTML được sanitize; URL nguồn mở trong trình duyệt hệ thống.
- API key, sync credential và master key không nằm trong SQLite hay snapshot.
- Snapshot dùng Argon2id để bọc master key và XChaCha20-Poly1305 cho từng object.
- Quên cả passphrase lẫn recovery key đồng nghĩa không thể giải mã cloud data.

## Phát hành

Workflow `release.yml` build installer ký số cho macOS, Windows, Linux và upload
artifacts cùng `latest.json` lên Cloudflare R2. Cần cấu hình repository secrets:

- `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`
- `TAURI_UPDATER_PUBKEY`
- Chứng thư Apple/Windows theo tài liệu Tauri code signing
- `R2_ACCESS_KEY_ID`, `R2_SECRET_ACCESS_KEY`, `R2_ENDPOINT`, `R2_BUCKET`
- Repository variable `UPDATE_BASE_URL`, URL public của bucket R2

