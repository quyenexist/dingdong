# DingDong: app hội thoại text → audio (Rust, macOS)

Repo: `quyenexist/dingdong` (private). **Bước 1, 2, 3, 3b, 3c và 4 ở mục 7 đã xong** (riêng Gemini của bước 4 chưa chạy thật), tiếp theo là bước 5.

**Khả thi: cao cho giọng đọc tự nhiên. Giọng điệu (vui, buồn, thì thầm) dùng Gemini TTS tùy chọn (mục 3).**

## 1. Đã chạy thử trên máy này (M5, macOS 26)
- Crate Rust chính thức `sherpa-onnx` 2.0.4 + Kokoro: build được, binary 27 MB, không cần Python hay Xcode. Tạo được hội thoại 3 giọng, xuất WAV/M4A.
- Kokoro v1.0 fp32: tải 350 MB, RAM ~770 MB, 10 phút audio mất ~3,5-4 phút. Bản int8 nhẹ hơn (132 MB) nhưng chậm hơn ~2,6 lần: **chọn fp32**.
- Cho model SenseVoice nghe lại: câu Trung và câu Anh đúng hết từ; câu trộn thì v1.0 đọc hỏng chữ "project", v1.1 (int8) đọc đúng. Mới thử 3 câu, chưa ai nghe bằng tai.
- **Cần bạn nghe:** `samples/kokoro-v1.0.wav` (v1.0) và `samples/kokoro-v1.1.wav` (v1.1).
- **Tốc độ gốc (1.0) hơi nhanh:** đo được 315 chữ Hán/phút, 205 từ Anh/phút. Ở 0.85: 271 và 182; ở 0.75: 220 và 147. Mặc định của app là **0.85**, có ba mức Chậm 0.75, Vừa 0.85, Nhanh 1.0 và thanh kéo. Mẫu: `samples/kokoro-v1.0-speed-0.85.wav`, `samples/kokoro-v1.0-speed-0.75.wav`.
- **Ngắt giữa từ (đã tìm ra nguyên nhân, đã sửa):** không phải do Kokoro. Thư viện `sherpa-onnx` cắt cứng sau 20 chữ (`max_words_in_sentence`), kể cả giữa từ, nên "大学同学" bị tách. App đọc cả câu một lượt thì hết khoảng lặng, nghe lại đúng chữ. Vì vậy **bỏ bước tự ngắt cụm** bằng AI hoặc `jieba-rs`; dấu `/` chỉ còn là chỗ ngắt nhẹ do người dùng tự thêm.
- **Từ bị nuốt (đã sửa):** thư viện bỏ qua mọi chữ số và từ ngoài từ điển mà không báo; 1.687 trong 10.000 từ Anh thông dụng bị mất ("questions", "wanted", "USB"). App tự dựng phoneme trong Rust: đọc số theo ngôn ngữ xung quanh, suy dạng `-s/-ed/-ing`, đánh vần từ lạ và báo cho người dùng. Còn 322 từ phải đánh vần, phần lớn là tên riêng.
- **Ba mức nghỉ:** `/` là ngắt nhẹ do model tự tạo; dấu phẩy 0,28 giây; hết câu 0,45 giây. Giữa hai lượt nói 0,5 giây, chỉnh được. Mệnh đề ngắn dưới 5 chữ thì đọc liền với mệnh đề bên cạnh.
- Từ Anh trong câu Trung: có dấu cách quanh từ thì chữ Hán bên cạnh không hỏng nữa. Giọng Trung vẫn đọc một số từ ("project") có âm sắc Trung.
- Code chạy thử: `poc/` (`src/main.rs` tạo giọng, `src/bin/hear.rs` nghe lại). Model không kèm theo, tải từ release `tts-models` và `asr-models` của `k2-fsa/sherpa-onnx`: `kokoro-multi-lang-v1_0.tar.bz2`, `kokoro-int8-multi-lang-v1_1.tar.bz2`, `sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17.tar.bz2`. `main.rs` tìm file tên `model.int8.onnx`; với bản fp32 thì đổi thành `model.onnx`.

## 2. Model local: cần, một model giọng
- Claude API không có TTS; endpoint TTS của OpenAI [ngừng ngày 6/1/2027](https://developers.openai.com/api/docs/guides/text-to-speech). Kokoro chạy offline, miễn phí, Apache-2.0.
- v1.0: 8 giọng Trung, 28 giọng Anh. v1.1: 100 giọng Trung, 3 giọng Anh (đều nữ). Đề xuất v1.0; chốt sau khi bạn nghe.
- Model nghe kiểm tra (SenseVoice int8, 163 MB): **tùy chọn**, app vẫn chạy khi không có. Cần xem lại license nếu phát hành.

## 3. Giọng điệu: đã chốt Kokoro + Gemini TTS tùy chọn
- Kokoro là mặc định, miễn phí, offline: chỉ có giọng, tốc độ, khoảng nghỉ, dấu câu.
- [Gemini TTS](https://ai.google.dev/gemini-api/docs/speech-generation): style theo từng lượt nói, có tiếng Trung; tốn phí, cần mạng. Tối đa 2 người/request, nên gọi từng câu để đủ 3 người.
- Gemini TTS chỉ chạy khi bạn bật và có key. Mỗi dòng thoại thêm ô giọng điệu (vui, buồn, thì thầm...), app ghi rõ là có tốn phí.
- Không làm: ZipVoice, Qwen3-TTS, CosyVoice3 (phải tự kiếm giọng mẫu hoặc quá nặng).

## 4. Học từ [takeworks](https://github.com/takeworks/takeworks)
Cùng kiểu stack (Tauri, React, Kokoro fp32). License AGPL-3.0: chỉ lấy ý tưởng, không chép code.
- **Nghe lại từng câu:** so chữ nghe được với kịch bản, chấm điểm, đánh dấu câu dưới ngưỡng. Kokoro đọc lần nào cũng giống nhau, nên câu lỗi phải sửa chữ hoặc đổi giọng, không đọc lại. Tiếng Trung so theo từng chữ Hán, bỏ qua chữ đồng âm.
- **Ghép tiếng:** cắt khoảng lặng, cân độ to từng câu, fade hai đầu, nghỉ 0,4-0,7 giây giữa lượt, chuẩn hóa độ to file cuối.
- **Cache** theo nội dung + ngôn ngữ + giọng: sửa một câu chỉ tạo lại câu đó.
- **Tải model:** ghim phiên bản, SHA-256, tải tiếp khi đứt, kiểm ổ trống, đọc thử một câu rồi mới báo xong.
- **Kịch bản AI:** viết nháp → lượt AI thứ hai đóng vai người nghe lần đầu, chỉ ra câu khó hiểu hoặc nghe như dịch → viết lại một lần. Kịch bản bạn tự nhập thì giữ nguyên.
- **Không lấy:** agent có tool, web server nội bộ, ffmpeg, khâu video. Quá nặng cho app này.

## 5. Thiết kế
- Rust làm gần hết, UI chỉ kết nối và hiển thị. `crates/core`: toàn bộ logic và trạng thái, có test. `src-tauri`: hai lệnh `dispatch` và `export`. `ui` (React): gửi `Action`, vẽ `Snapshot`; kiểu TypeScript sinh từ Rust bằng `ts-rs`.
- Kịch bản 1-3 người, mỗi dòng `Tên: nội dung`, mỗi người một giọng và tốc độ. Xuất WAV và M4A (`afconvert` có sẵn).
- AI viết kịch bản theo kiểu takeworks: gọi CLI đã đăng nhập, không cần API key. Claude dùng `claude -p`, ChatGPT dùng `codex exec`, Gemini dùng `agy` (Antigravity CLI). Máy này đã có `claude` và `codex`, chưa có `agy`.
  - Code: `cli.rs` gọi CLI, `writer.rs` viết nháp → nghe thử → viết lại. Thử từ terminal: `cargo run --example write -- claude chinese 2 "chủ đề" .claude-personal`.
  - **Nhiều tài khoản Claude** (`~/.claude`, `~/.claude-*`): app không tự đoán, bắt người dùng chọn, vì có thể lỡ dùng tài khoản công ty.
  - Codex vẫn đọc `~/.codex/AGENTS.md` dù có `--ignore-user-config`, nên app cho nó `CODEX_HOME` tạm với `auth.json` là symlink. Đã thử: Codex ghi xuyên symlink, file đăng nhập thật vẫn được cập nhật.
  - `agy` không có cờ tắt tool hay bỏ cấu hình người dùng; app chạy ở `--mode default --sandbox`, lệnh cần duyệt sẽ bị từ chối. Viết theo tài liệu, chưa chạy thật.
  - Chạy tách biệt: không tool, không đọc file, không dùng cấu hình hay MCP của người dùng, chạy trong thư mục tạm, có giới hạn thời gian, hủy là tắt cả tiến trình con.
  - App tự tìm CLI, kiểm tra đã đăng nhập chưa, và hiện lệnh cần chạy nếu thiếu (ví dụ `codex login`). App mở từ Finder không có PATH của shell, nên phải tìm cả `~/.local/bin` và `/opt/homebrew/bin`.
  - Đầu vào: chủ đề, ngôn ngữ, trình độ, số người, độ dài. Đầu ra: kịch bản JSON, kiểm tra cấu trúc trước khi dùng.
  - Gemini TTS là ngoại lệ: cần API key Gemini, lưu trong Keychain.
- Pinyin: lấy từ chính từ điển của giọng đọc (`crates/core/data/pinyin.txt`) nên chữ hiện ra khớp với tiếng đọc; hiện trên chữ Hán ở cả màn Soạn và Nghe, bật/tắt được. Sửa pinyin khi chữ đa âm bị đoán sai chỉ đổi phần hiển thị, không đổi cách Kokoro đọc.

## 6. UI: phong cách LINE, bố cục desktop
Theo [LINE Design System for Messenger](https://designsystem.line.me/LDSM/components). Bộ này làm cho điện thoại và không có code web, nên lấy màu, chữ, quy tắc component rồi tự dựng bằng React; bố cục thì làm lại cho desktop.
```text
SOẠN                                       [ Soạn | Nghe ]
+-------------+-----------------------+------------------------------+
| Hội thoại   | NGƯỜI NÓI             | LỜI THOẠI     [Viết bằng AI] |
|             | (1) Lan               | 3 câu chưa có âm thanh   [⟳] |
|             |                       | (1) 你好，你想喝什么？       |
| Quán cà phê |     Giọng nữ 1 ▾   ▶  | (2) A latte, please.         |
| Phỏng vấn   | (2) Tom               | (1) 这个 project 很...    ⚠  |
|             |     Giọng nam 2 ▾  ▶  |------------------------------|
|             | (3) + Thêm người      | (1)(2)(3) | [ngắt]           |
| + Mới       |                       | Nhập câu...           [Thêm] |
+-------------+-----------------------+------------------------------+

NGHE                                       [ Soạn | Nghe ]
+-------------+------------------------------------------------------+
| Hội thoại   | (1) Lan                                              |
|             |  ( 你好，你想喝什么？ )                              |
| Quán cà phê |                           ( A latte, please. ) (2)   |
| Phỏng vấn   | (1) Lan                                              |
|             |  ( 这个 project 很有意思 )  <- câu đang đọc, sáng lên |
| + Mới       |------------------------------------------------------|
|             | ▶  0:21 / 1:45  ====o----------         [Xuất file]  |
+-------------+------------------------------------------------------+
```
**Ba phần chính**
- **Chọn giọng (1, 2, 3):** mỗi người một thẻ có icon người đang nói với màu riêng (xanh lá, xanh dương, cam), tên, giọng, tốc độ. Bấm vào giọng mở danh sách có chip lọc (Trung, Anh, nam, nữ), mỗi giọng có ▶ nghe thử. Tối đa 3 người; bỏ trống thẻ 2, 3 là độc thoại.
- **Thêm câu, một chỗ duy nhất:** ô nhập cố định ở dưới cột lời thoại. Chọn người bằng icon màu (hoặc Cmd+1/2/3), gõ, Enter là thêm; app tự chuyển sang người kế tiếp. Dán cả đoạn `Tên: nội dung` vào đây thì tự tách câu. Câu đã có: bấm để sửa, kéo đổi thứ tự.
- **Nghe lại dạng bong bóng chat:** tạo âm thanh xong thì tự chuyển sang màn Nghe. Người 1 và 3 bên trái, người 2 bên phải, màu theo thẻ người nói. Câu đang đọc sáng lên và tự cuộn theo; bấm bong bóng để nghe từ câu đó; câu có ⚠ thì bấm "Sửa" để về đúng câu ở màn Soạn.

**Hợp với desktop**
- Cửa sổ hẹp (dưới ~1000 px) thì danh sách hội thoại thu lại. Không dùng bottom navigation, bottom sheet, nút nổi của bản điện thoại.
- Phím: Cmd+Enter tạo âm thanh, Cmd+E xuất, Space phát/dừng ở màn Nghe. Mọi nút dùng được bằng bàn phím, có viền focus.

**Phong cách lấy từ LINE**
- Màu: xanh `#06C755` cho nút chính và trạng thái bật; đỏ `#FF334B` cho xóa; chữ `#111111`, chữ phụ `#777777`, đường kẻ `#EFEFEF`, nền phụ `#F5F5F5`. Chế độ tối: chữ trắng, nền `#111111`/`#1F1F1F`.
- Mỗi màn hình chỉ một nút xanh đặc, nằm bên phải (Nghe: "Xuất file"); nút phụ kiểu viền xám. Màn Soạn không có nút xanh: tạo âm thanh là icon đồng bộ trong dòng thông báo ở đầu danh sách câu.
- Nút bo góc nhẹ; bong bóng và chip bo tròn; phẳng, không đổ bóng nặng, không gradient.
- Font hệ thống (Hán: PingFang SC). Tên hội thoại 19 đậm, lời thoại 16, chữ phụ 13, không nhỏ hơn 12. Lề 16.
- Chip bo tròn để lọc; toast tối mờ cho "Đã xuất file"; popup giữa màn hình chỉ cho việc cần xác nhận.
- Chữ trắng trên xanh LINE có tương phản thấp: nút dùng chữ đậm, còn bong bóng dùng nền xanh nhạt với chữ đen.
- Chỉ mượn phong cách: không dùng logo, nhân vật, icon hay tên LINE.

**Các phần khác**
- **Viết bằng AI:** ngăn bên phải gồm chủ đề, ngôn ngữ, trình độ, số người, độ dài, provider. Câu thoại hiện dần; kịch bản cũ chỉ bị thay khi bấm "Dùng kịch bản này".
- **Tạo âm thanh:** chỉ tạo câu mới hoặc đã sửa, hiện "3/12 câu", hủy được. Lỗi một câu thì các câu khác vẫn dùng được.
- **⚠ câu nghi đọc sai:** bấm để so chữ nghe được với chữ gốc, kèm gợi ý sửa chữ hoặc đổi giọng.
- **Ngắt nhẹ:** vạch mờ trong câu ở màn Soạn, bấm giữa hai chữ để thêm hoặc bỏ.
- **Giọng điệu:** chip ở từng câu trong màn Soạn, chỉ hiện khi bật Gemini TTS.
- **Lần đầu mở:** tải model giọng có tiến độ, vẫn viết kịch bản được trong lúc chờ; kèm một hội thoại mẫu.
- **Cài đặt:** trạng thái từng CLI (đã cài, đã đăng nhập, lệnh cần chạy), key Gemini TTS, model giọng (tải, xóa, dung lượng).
- Trạng thái trống, đang tải, lỗi, mất mạng, chưa cài hoặc chưa đăng nhập CLI đều có màn hình riêng và không làm nhảy bố cục.

## 7. Các bước
1. ✅ Khung app, tải model, đọc một câu. Xong khi: bản `.app` phát được tiếng Trung và Anh.
2. ✅ Kịch bản 1-3 người, pinyin, nghe thử giọng, cache, ghép tiếng, hủy, xuất file. Xong khi: dùng trọn vẹn không cần AI.
3. ✅ Nghe lại và chấm câu (model SenseVoice, tải tùy chọn 239 MB trong Cài đặt). So theo âm, bỏ qua chữ đồng âm và hư từ. Đo trên 80 clip đọc mới: báo 4; bắt đủ 4 clip hỏng cũ. Xong khi: bắt được câu "project" và câu "大学同学" hỏng ở mục 1 và không báo nhầm trên bộ câu mẫu đọc đúng.
3b. ✅ Giao diện mặc định tiếng Anh, đổi sang tiếng Việt trong Cài đặt. Thông báo lỗi từ Rust cũng theo ngôn ngữ này. Chữ ở `ui/src/strings.ts`; tính năng mới phải có đủ hai ngôn ngữ.
3c. ✅ Ô nhập và ô sửa câu (`BreakInput.tsx`) vẽ `/` thành vạch ngắt, có nút chèn. `/` nằm giữa hai chữ Latin hoặc hai chữ số ("and/or", "1/2") là dấu thường; quy tắc này có ở cả `text.rs` và `BreakInput.tsx`, sửa thì sửa cả hai.
4. ✅ (trừ `agy`) AI qua CLI + lượt người nghe thử. `claude` mất khoảng 7-20 giây, `codex` khoảng 13 giây cho 8 câu. Xong khi: `claude` và `codex` tạo được kịch bản thật, `agy` cũng vậy sau khi cài; chưa cài, chưa đăng nhập hay mất mạng đều báo rõ.
5. Gemini TTS có giọng điệu. Xong khi: cùng một câu Trung với hai giọng điệu nghe khác nhau rõ, và hội thoại 3 người giữ đúng giọng từng người.

Rủi ro: chữ Hán đa âm đọc sai mà bước nghe lại khó bắt, vì chữ nghe ra có thể vẫn đúng.

## 8. Đã chốt
- AI kiểu takeworks (CLI đã đăng nhập). Dùng cá nhân, không ký app. Có pinyin.
- Không làm: bản dịch, phụ đề SRT, MP3, phồn thể, giọng ngoài phổ thông. Giao diện mặc định tiếng Anh, có tiếng Việt.
- **Còn mở:** Kokoro v1.0 hay v1.1, chốt sau khi người dùng nghe mẫu. Mặc định v1.0.
