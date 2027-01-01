# PikPok: app hội thoại text → audio (Rust, macOS)

Tên đã chốt: PikPok, thư mục `pikpok`. Trùng tên một hãng game, nên xem lại nếu phát hành. Chưa code phần app; bắt đầu từ bước 1 ở mục 7.

**Khả thi: cao cho giọng đọc tự nhiên. Giọng điệu (vui, buồn, thì thầm) dùng Gemini TTS tùy chọn (mục 3).**

## 1. Đã chạy thử trên máy này (M5, macOS 26)
- Crate Rust chính thức `sherpa-onnx` 2.0.4 + Kokoro: build được, binary 27 MB, không cần Python hay Xcode. Tạo được hội thoại 3 giọng, xuất WAV/M4A.
- Kokoro v1.0 fp32: tải 350 MB, RAM ~770 MB, 10 phút audio mất ~3,5-4 phút. Bản int8 nhẹ hơn (132 MB) nhưng chậm hơn ~2,6 lần: **chọn fp32**.
- Cho model SenseVoice nghe lại: câu Trung và câu Anh đúng hết từ; câu trộn thì v1.0 đọc hỏng chữ "project", v1.1 (int8) đọc đúng. Mới thử 3 câu, chưa ai nghe bằng tai.
- **Cần bạn nghe:** `samples/kokoro-v1.0.wav` (v1.0) và `samples/kokoro-v1.1.wav` (v1.1).
- **Tốc độ gốc (1.0) hơi nhanh:** đo được 315 chữ Hán/phút, 205 từ Anh/phút. Ở 0.85: 271 và 182; ở 0.75: 220 và 147. Mặc định của app là **0.85**, có ba mức Chậm 0.75, Vừa 0.85, Nhanh 1.0 và thanh kéo. Mẫu: `samples/kokoro-v1.0-speed-0.85.wav`, `samples/kokoro-v1.0-speed-0.75.wav`.
- **Ngắt cụm trong câu (quan trọng nhất cho tiếng Trung):** câu dài không dấu phẩy bị ngắt sai chỗ. "...很久没见的大学同学" bị ngắt ~0,3 giây giữa từ "同学" và đọc hỏng ở cả 8 giọng v1.0. Thêm dấu phẩy theo cụm nghĩa thì 8/8 giọng ngắt đúng chỗ, nghe lại đúng chữ (1 giọng sai 1 chữ hư từ). Mới thử 2 câu. Có thể do thư viện tự cắt câu dài; cần tìm nguyên nhân ở bước 1. Mẫu: `samples/ngat-cum-so-sanh.wav` (gốc, đã ngắt, gốc 2, đã ngắt 2).
  - Cách làm: trong lời thoại dùng dấu `/` để ngắt cụm. Khi gửi cho Kokoro đổi thành dấu phẩy; trên màn hình chỉ hiện vạch mờ, không hiện dấu phẩy.
  - Ngắt cụm là **tự động**, người dùng không phải làm gì: AI viết kịch bản kèm sẵn `/`; câu tự nhập thì app tự thêm `/` ngay sau khi nhấn Enter; app kiểm tra chữ không bị đổi. Bấm giữa hai chữ để thêm hoặc bỏ vạch bằng tay.
  - Bản thân Kokoro không tự ngắt đáng tin, nên app ngắt trước rồi mới đưa cho Kokoro. Hai cách, đã thử:
    - AI (`claude -p --model haiku`, tắt hết tool): 4/4 câu cần ngắt đều hợp lý, giữ nguyên chữ. **Cách chính.**
    - Offline (`jieba-rs` + luật, `poc/seg/`): tức thì, không cần mạng, nhưng 3/8 câu cắt sai cụm (ví dụ "很久没/见的"). **Dự phòng** khi không có AI hoặc mất mạng; cần chỉnh luật trên bộ câu lớn hơn.
    - Mẫu: `samples/tu-ngat.wav` (4 câu, mỗi câu bản gốc rồi bản AI ngắt).
  - Cụm Trung dài hơn ~12 chữ mà không có chỗ ngắt thì cảnh báo. Khoảng lặng rơi vào giữa một từ thì đánh dấu ⚠.
  - Ký tự không có tác dụng ngắt: dấu cách, `-`. Dấu `、` giống dấu phẩy.
- **Ba mức nghỉ.** Ngắt cụm phải rất nhẹ, không dừng hẳn như dấu phẩy:
  - Cụm `/`: ~0,1 giây. Gửi dấu phẩy với `silence_scale = 0.08`, đo được 0,09-0,16 giây trên 2 giọng, nghe lại đúng chữ 6/6 câu. Mẫu: `samples/ngat-nhe.wav`.
  - Dấu phẩy thật: ~0,3 giây. App kéo dài khoảng lặng tại đó sau khi tạo (chưa thử).
  - Hết câu: 0,45 giây, app tách ở `。！？.!?` rồi chèn. Giữa hai lượt nói: 0,5 giây, chỉnh được.
  - Không phải vạch nào cũng thành khoảng lặng: cụm quá ngắn như "我昨天/" bị Kokoro đọc liền, vẫn tự nhiên.
- Chữ "project" trong câu trộn vẫn hỏng với v1.0 ở cả ba tốc độ.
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
- Tauri 2 + React + TypeScript như `xuexi`; parse, AI, TTS, ghép audio nằm trong Rust. Thư mục mới, không sửa project cũ.
- Kịch bản 1-3 người, mỗi dòng `Tên: nội dung`, mỗi người một giọng và tốc độ. Xuất WAV và M4A (`afconvert` có sẵn).
- AI viết kịch bản theo kiểu takeworks: gọi CLI đã đăng nhập, không cần API key. Claude dùng `claude -p`, ChatGPT dùng `codex exec`, Gemini dùng `agy` (Antigravity CLI). Máy này đã có `claude` và `codex`, chưa có `agy`.
  - Chạy tách biệt: không tool, không đọc file, không dùng cấu hình hay MCP của người dùng, chạy trong thư mục tạm, có giới hạn thời gian, hủy là tắt cả tiến trình con.
  - App tự tìm CLI, kiểm tra đã đăng nhập chưa, và hiện lệnh cần chạy nếu thiếu (ví dụ `codex login`). App mở từ Finder không có PATH của shell, nên phải tìm cả `~/.local/bin` và `/opt/homebrew/bin`.
  - Đầu vào: chủ đề, ngôn ngữ, trình độ, số người, độ dài. Đầu ra: kịch bản JSON, kiểm tra cấu trúc trước khi dùng.
  - Gemini TTS là ngoại lệ: cần API key Gemini, lưu trong Keychain.
- Pinyin: dùng `pinyin-pro` như `xuexi`, hiện trên chữ Hán ở cả màn Soạn và Nghe, bật/tắt được. Sửa pinyin khi chữ đa âm bị đoán sai chỉ đổi phần hiển thị, không đổi cách Kokoro đọc.

## 6. UI: phong cách LINE, bố cục desktop
Theo [LINE Design System for Messenger](https://designsystem.line.me/LDSM/components). Bộ này làm cho điện thoại và không có code web, nên lấy màu, chữ, quy tắc component rồi tự dựng bằng React; bố cục thì làm lại cho desktop.
```text
SOẠN                                       [ Soạn | Nghe ]
+-------------+-----------------------+------------------------------+
| Hội thoại   | NGƯỜI NÓI             | LỜI THOẠI     [Viết bằng AI] |
|             | (1) Lan               | (1) 你好，你想喝什么？       |
| Quán cà phê |     Giọng nữ 1 ▾   ▶  | (2) A latte, please.         |
| Phỏng vấn   | (2) Tom               | (1) 这个 project 很...    ⚠  |
|             |     Giọng nam 2 ▾  ▶  |------------------------------|
|             | (3) + Thêm người      | (1)(2)(3)  Nhập câu...   [+] |
| + Mới       |                       |              [Tạo âm thanh]  |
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
- **Chọn giọng (1, 2, 3):** mỗi người một thẻ đánh số, có màu, tên, giọng, tốc độ. Bấm vào giọng mở danh sách có chip lọc (Trung, Anh, nam, nữ), mỗi giọng có ▶ nghe thử. Tối đa 3 người; bỏ trống thẻ 2, 3 là độc thoại.
- **Thêm câu, một chỗ duy nhất:** ô nhập cố định ở dưới cột lời thoại. Chọn người bằng nút 1, 2, 3 (hoặc Cmd+1/2/3), gõ, Enter là thêm; app tự chuyển sang người kế tiếp. Dán cả đoạn `Tên: nội dung` vào đây thì tự tách câu. Câu đã có: bấm để sửa, kéo đổi thứ tự.
- **Nghe lại dạng bong bóng chat:** tạo âm thanh xong thì tự chuyển sang màn Nghe. Người 1 và 3 bên trái, người 2 bên phải, màu theo thẻ người nói. Câu đang đọc sáng lên và tự cuộn theo; bấm bong bóng để nghe từ câu đó; câu có ⚠ thì bấm "Sửa" để về đúng câu ở màn Soạn.

**Hợp với desktop**
- Cửa sổ hẹp (dưới ~1000 px) thì danh sách hội thoại thu lại. Không dùng bottom navigation, bottom sheet, nút nổi của bản điện thoại.
- Phím: Cmd+Enter tạo âm thanh, Cmd+E xuất, Space phát/dừng ở màn Nghe. Mọi nút dùng được bằng bàn phím, có viền focus.

**Phong cách lấy từ LINE**
- Màu: xanh `#06C755` cho nút chính và trạng thái bật; đỏ `#FF334B` cho xóa; chữ `#111111`, chữ phụ `#777777`, đường kẻ `#EFEFEF`, nền phụ `#F5F5F5`. Chế độ tối: chữ trắng, nền `#111111`/`#1F1F1F`.
- Mỗi màn hình chỉ một nút xanh đặc, nằm bên phải (Soạn: "Tạo âm thanh"; Nghe: "Xuất file"); nút phụ kiểu viền xám.
- Nút bo góc nhẹ; bong bóng và chip bo tròn; phẳng, không đổ bóng nặng, không gradient.
- Font hệ thống (Hán: PingFang SC). Tên hội thoại 19 đậm, lời thoại 16, chữ phụ 13, không nhỏ hơn 12. Lề 16.
- Chip bo tròn để lọc; toast tối mờ cho "Đã xuất file"; popup giữa màn hình chỉ cho việc cần xác nhận.
- Chữ trắng trên xanh LINE có tương phản thấp: nút dùng chữ đậm, còn bong bóng dùng nền xanh nhạt với chữ đen.
- Chỉ mượn phong cách: không dùng logo, nhân vật, icon hay tên LINE.

**Các phần khác**
- **Viết bằng AI:** ngăn bên phải gồm chủ đề, ngôn ngữ, trình độ, số người, độ dài, provider. Câu thoại hiện dần; kịch bản cũ chỉ bị thay khi bấm "Dùng kịch bản này".
- **Tạo âm thanh:** chỉ tạo câu mới hoặc đã sửa, hiện "3/12 câu", hủy được. Lỗi một câu thì các câu khác vẫn dùng được.
- **⚠ câu nghi đọc sai:** bấm để so chữ nghe được với chữ gốc, kèm gợi ý sửa chữ hoặc đổi giọng.
- **Ngắt cụm:** vạch mờ `/` trong câu ở màn Soạn, bấm để thêm hoặc bỏ. Mặc định app tự ngắt.
- **Giọng điệu:** chip ở từng câu trong màn Soạn, chỉ hiện khi bật Gemini TTS.
- **Lần đầu mở:** tải model giọng có tiến độ, vẫn viết kịch bản được trong lúc chờ; kèm một hội thoại mẫu.
- **Cài đặt:** trạng thái từng CLI (đã cài, đã đăng nhập, lệnh cần chạy), key Gemini TTS, model giọng (tải, xóa, dung lượng).
- Trạng thái trống, đang tải, lỗi, mất mạng, chưa cài hoặc chưa đăng nhập CLI đều có màn hình riêng và không làm nhảy bố cục.

## 7. Các bước
1. Khung app, tải model, đọc một câu. Xong khi: bản `.app` phát được tiếng Trung và Anh.
2. Kịch bản 1-3 người, pinyin, nghe thử giọng, cache, ghép tiếng, hủy, xuất file. Xong khi: dùng trọn vẹn không cần AI.
3. Nghe lại và chấm điểm câu. Xong khi: bắt được câu "project" và câu "大学同学" hỏng ở mục 1 và không báo nhầm trên bộ câu mẫu đọc đúng.
4. AI qua CLI + lượt người nghe thử. Xong khi: `claude` và `codex` tạo được kịch bản thật, `agy` cũng vậy sau khi cài; chưa cài, chưa đăng nhập hay mất mạng đều báo rõ.
5. Gemini TTS có giọng điệu. Xong khi: cùng một câu Trung với hai giọng điệu nghe khác nhau rõ, và hội thoại 3 người giữ đúng giọng từng người.

Rủi ro: chữ Hán đa âm đọc sai mà bước nghe lại khó bắt, vì chữ nghe ra có thể vẫn đúng.

## 8. Đã chốt
- AI kiểu takeworks (CLI đã đăng nhập). Dùng cá nhân, không ký app. Có pinyin.
- Không làm: bản dịch, phụ đề SRT, MP3, phồn thể, giọng ngoài phổ thông. Giao diện tiếng Việt.
- **Còn mở:** Kokoro v1.0 hay v1.1, chốt sau khi người dùng nghe mẫu. Mặc định v1.0.
