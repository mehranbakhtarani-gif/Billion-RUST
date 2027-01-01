# Billion-RUST — نقشه راه و دفتر پیگیری پروژه

> **هدف این فایل:** مرجع واحد برای ثبت کارهای انجام‌شده، کارهای نیمه‌تمام و مسیر باقی‌مانده پروژه. این فایل باید در هر مرحله توسعه به‌روزرسانی شود؛ وضعیت‌ها بر اساس کد، تست و شواهد مخزن تعیین می‌شوند، نه صرفاً برنامه یا سند طراحی.

- آخرین بازبینی: 2027-01-02
- آخرین اعتبارسنجی مرحله ۳۲: PWA CI شماره [53185979108](https://github.com/mehranbakhtarani-gif/Billion-RUST/actions/runs/53185979108) و Rust CI شماره [53185979208](https://github.com/mehranbakhtarani-gif/Billion-RUST/actions/runs/53185979208) روی commit `1f608c7cb144561e6a197e7db9189c7560d67e82` موفق شدند.
- آخرین اصلاح امنیتی: envelope کلید DEK پیش از اجرای KDF اعتبارسنجی می‌شود؛ تست تضمین می‌کند envelope خراب باعث اجرای KDF نمی‌شود. تست race خواندن IndexedDB نیز هم لغو تراکنش و هم invalidation نشست را به‌عنوان شکست امن می‌پذیرد.
- آخرین اصلاح CI مرورگری: اجرای PWA شماره [53175123973](https://github.com/mehranbakhtarani-gif/Billion-RUST/actions/runs/53175123973) موفق شد؛ شامل build ماژول KDF مرورگر، TypeScript check، تست‌های Vitest، تست‌های Playwright/Chromium و Vite build. اجرای Rust شماره [53175179111](https://github.com/mehranbakhtarani-gif/Billion-RUST/actions/runs/53175179111) نیز موفق شد؛ شامل fmt، workspace tests، Clippy با warnings-as-errors و بررسی‌های PostgreSQL.
- مخزن: `mehranbakhtarani-gif/Billion-RUST`
- شاخه کاری بررسی‌شده: `feat/accounting-domain-kernel`
- آخرین HEAD مستندشده شاخه کاری: `1f608c7cb144561e6a197e7db9189c7560d67e82`؛ وضعیت branch/PR باید پیش از هر تغییر بعدی دوباره fetch شود.
- PR کاری: [#1 — Draft](https://github.com/mehranbakhtarani-gif/Billion-RUST/pull/1)
- شاخه `main`: **نباید در این فرایند مستقیماً تغییر کند.**
- مخزن Hesab2: مرجع کشف قابلیت‌ها و رفتارهاست؛ نه الگوی اجباری کد یا معماری مقصد.

## وضعیت آخرین اعتبارسنجی CI

- اجرای PWA شماره [53175123973](https://github.com/mehranbakhtarani-gif/Billion-RUST/actions/runs/53175123973) و اجرای Rust شماره [53175179111](https://github.com/mehranbakhtarani-gif/Billion-RUST/actions/runs/53175179111) هر دو با نتیجه success کامل شدند. PWA شامل check، unit tests، Playwright/Chromium و build است؛ Rust شامل fmt، workspace tests، Clippy و تست‌های PostgreSQL است. اجرای PWA روی commit کد `49267d00dc1078e2044136cc2bb1ceafd20f5311` و اجرای Rust روی HEAD مستندشده `cdbed1fd102929d7e14a138e171833d5edb9086f` ثبت شده‌اند.


- آخرین اجرای بررسی‌شده پیش از اصلاح Clippy، روی HEAD برابر با `7478bc3c2cda0f925076d2cd0c1e9c142e2bf990`، در [اجرای CI شماره 53106161981](https://github.com/mehranbakhtarani-gif/Billion-RUST/actions/runs/53106161981) ناموفق شد.
- `cargo fmt --all` و `cargo test --workspace --all-targets` موفق شدند؛ Clippy به‌دلیل lint مربوط به `manual_range_contains` در اعتبارسنجی نسخه schema محلی شکست خورد و مراحل PostgreSQL اجرا نشدند.
- عبارت مقایسه بازه در `crates/accounting-local-store/src/lib.rs` در commit `91b70fed2b68971b58fbf907a4dc092f16428430` اصلاح شد. نتیجه CI روی HEAD جدید هنوز باید بررسی شود؛ این اصلاح تا تأیید اجرای جدید، موفقیت CI محسوب نمی‌شود.

## راهنمای وضعیت

- `[x]` انجام شده و شواهد آن در کد/تست/سند موجود است.
- `[ ]` انجام نشده یا هنوز معیار پذیرش آن تکمیل نشده است.
- موارد نیمه‌تمام با برچسب **نیمه‌تمام** مشخص شده‌اند و تا تکمیل معیار پذیرش نباید تیک بخورند.
- وجود ADR یا طرح معماری به‌تنهایی به معنی پیاده‌سازی قابلیت نیست.
- هر بار که کاری تکمیل می‌شود، همین فایل، تاریخ بازبینی، SHA و نتیجه تست‌های مرتبط به‌روزرسانی شوند.

---

## 1. شروع پروژه و پایه مخزن

- [x] ایجاد مخزن مستقل Billion-RUST و Rust workspace اولیه.
- [x] ایجاد ساختار چند crate برای Domain، Application، Infrastructure، API، Server و Local Store.
- [x] ایجاد خط CI برای فرمت، تست‌های workspace و Clippy.
- [x] تعیین قاعده عدم استفاده از داده نمونه/آزمایشی در runtime و production.
- [x] تعریف سیاست نگهداری تاریخچه و حذف فایل‌ها: حذف قابلیت یا فایل مرجع بدون بررسی وابستگی و تأیید مجاز نیست.
- [x] ایجاد شاخه کاری مستقل `feat/accounting-domain-kernel` و PR Draft به مقصد `main`.
- [x] حفظ `main` به‌عنوان شاخه محافظت‌شده فرایند توسعه؛ همه تغییرهای این مسیر روی شاخه کاری انجام می‌شوند.

## 2. بررسی Hesab2 و استخراج دامنه حسابداری

- [x] شناسایی ساختار منبع Hesab2 و ثبت نقشه اولیه قابلیت‌ها.
- [x] ایجاد ماتریس برابری قابلیت‌ها: [hesab2-feature-parity-matrix.md](migration/hesab2-feature-parity-matrix.md).
- [x] ثبت وضعیت مهاجرت دامنه حسابداری: [accounting-domain-status.md](migration/accounting-domain-status.md).
- [x] ثبت ساختار و ملاحظات بررسی مخزن مرجع: [hesab2-source-structure-review.md](migration/hesab2-source-structure-review.md).
- [ ] استخراج رفتاری کامل هر قابلیت Hesab2 شامل قواعد، اعتبارسنجی، محاسبات، گردش‌کار، مجوزها، گزارش‌ها، import/export، audit و رفتار آفلاین.
- [ ] افزودن تست‌های parity برای هر قابلیت پیش از اعلام برابری رفتاری.
- [ ] بررسی و تعیین تکلیف تمام قابلیت‌های ماتریس؛ هیچ قابلیت فهرست‌شده‌ای بدون تأیید صریح حذف یا ساده نشود.

## 3. هسته دامنه حسابداری (Domain Kernel)

- [x] پیاده‌سازی Money دقیق با integer minor units و پشتیبانی از بازه signed `i128`؛ بدون محاسبات floating-point.
- [x] پیاده‌سازی مدل حساب و Chart of Accounts با گروه‌بندی و ماهیت typed.
- [x] پیاده‌سازی سلسله‌مراتب حساب‌ها و اعتبارسنجی روابط.
- [x] پیاده‌سازی مدل سند حسابداری، ردیف‌ها و وضعیت سند.
- [x] پیاده‌سازی قواعد توازن و اعتبارسنجی ثبت سند.
- [x] پیاده‌سازی تاریخ جلالی و قواعد دوره مالی/قفل دوره.
- [x] پیاده‌سازی General Ledger و Trial Balance.
- [x] پیاده‌سازی صورت‌های مالی پایه بر مبنای دفتر کل: ترازنامه، سود و زیان و خلاصه جریان نقد/بانک.
- [x] پیاده‌سازی گزارش انتساب مانده اشخاص به حساب‌های کنترلی دریافتنی/پرداختنی.
- [x] پوشش تستی مرزهای عددی و round-trip مقدارهای signed `i128` در PostgreSQL.
- [ ] تکمیل قواعد بستن سال مالی، اسناد افتتاحیه/اختتامیه و سود انباشته مطابق رفتار Hesab2.
- [ ] تکمیل چرخه اصلاح سند، برگشت/ابطال و ارجاع به سند اصلی.
- [ ] تکمیل چندارزی، نرخ ارز و تسعیر؛ تا زمان تکمیل، محدودیت‌های فعلی باید آشکار بمانند.
- [ ] تکمیل گزارش‌های مالی و مدیریتی باقی‌مانده و تطبیق خروجی با Hesab2.

## 4. لایه Application و قراردادهای Use Case

- [x] تعریف قراردادهای async و مستقل از runtime برای Repositoryها و Unit of Work.
- [x] پیاده‌سازی Queryهای تراز آزمایشی، صورت‌های مالی و گزارش اشخاص.
- [x] پیاده‌سازی قراردادهای احراز هویت، tenant و actor context.
- [x] پیاده‌سازی فرمان ثبت قطعی سند با اعتبارسنجی و تراکنش.
- [x] تعریف idempotency برای ثبت سند؛ fingerprint، replay دقیق و تعارض استفاده مجدد از کلید.
- [x] تعریف قراردادهای اولیه عملیات آفلاین، draft، commit، outbox، push/pull و cursor.
- [x] تعریف قراردادهای مجوز آفلاین و envelope امضاشده دستگاه.
- [ ] تکمیل قراردادهای Application برای تمام ماژول‌های باقی‌مانده ERP.
- [ ] تکمیل قراردادهای کاربردی مدیریت کاربر، دعوت، نقش‌ها، تنظیمات شرکت و دوره مالی.
- [ ] تثبیت قراردادهای کلاینت برای داده‌های محلی، گزارش‌های آفلاین و محدودیت تازگی داده.
- [ ] مستندسازی و تست سازگاری نسخه‌ای DTOها و operation schemaها.

## 5. پایگاه داده مرکزی و Infrastructure

- [x] ایجاد schema اولیه PostgreSQL برای tenantها، کاربران/عضویت‌ها، نقش‌ها، حساب‌ها، اشخاص، اسناد و ردیف‌ها.
- [x] اعمال جداسازی tenant با PostgreSQL Row-Level Security.
- [x] ایجاد نقش runtime محدود و جدا از مالک schema؛ بررسی مجوزهای حداقلی در CI.
- [x] پیاده‌سازی آداپتور SQLx برای خواندن اطلاعات حسابداری و ثبت سند.
- [x] اجرای کنترل مجوز و عضویت درون تراکنش ثبت سند.
- [x] استفاده از advisory lockهای تراکنشی برای هم‌زمانی عملیات حساس.
- [x] ثبت audit event در همان تراکنش ثبت قطعی سند.
- [x] immutable بودن سند Posted و ردیف‌های آن در مسیرهای فعلی.
- [x] پیاده‌سازی migrationهای نسخه‌دار PostgreSQL با SQLx migrator و runner مجزا.
- [x] تست اجرای دوباره migration و کنترل version/checksum در CI.
- [ ] تکمیل فرایند عملیاتی provision نقش production، مدیریت secret و چرخش credential.
- [ ] تکمیل سیاست backup، restore و disaster recovery پایگاه داده مرکزی.
- [ ] تکمیل پایش عملیاتی، metrics، tracing، alerting و ظرفیت‌سنجی.
- [ ] بازبینی امنیتی مستقل schema، RLS، نقش runtime و مسیرهای جدید نوشتن.

## 6. API، احراز هویت و اجرای سرور

- [x] ایجاد آداپتور HTTP مبتنی بر Axum با وابستگی runtime به Application.
- [x] ایجاد endpoint سلامت عمومی `GET /health/live`.
- [x] ایجاد endpoint آماده‌به‌کاری `GET /health/ready` در Server.
- [x] ایجاد endpoint مجوزدار Trial Balance.
- [x] تعریف پورت مستقل Application برای اعتبارسنجی هویت Bearer.
- [x] پیاده‌سازی verifier عمومی OIDC JWT/JWKS با الگوریتم‌های نامتقارن و کنترل issuer/audience/expiry.
- [x] ایجاد composition root مستقل در `accounting-server`.
- [x] کنترل اتصال PostgreSQL و بارگذاری OIDC discovery/JWKS پیش از بازشدن listener.
- [x] پیاده‌سازی graceful shutdown.
- [x] جداسازی اجرای migration از runtime سرور.
- [ ] انتخاب و پیکربندی ارائه‌دهنده واقعی OIDC و مدیریت امن کلیدها/secretهای محیط production.
- [ ] پیاده‌سازی Browser BFF یا جریان امن کلاینت مرورگر، Cookie و CSRF در صورت انتخاب این پلتفرم.
- [ ] تکمیل rate limiting، سیاست‌های امنیت HTTP، TLS در gateway و تنظیمات production.
- [ ] تکمیل endpointهای نوشتن و APIهای ماژول‌های حسابداری/ERP.
- [ ] تکمیل introspection برای opaque tokenها در صورت نیاز ارائه‌دهنده منتخب.
- [ ] افزودن آزمون نفوذ و تست قرارداد API برای تمام endpointهای جدید.

## 7. معماری آفلاین و همگام‌سازی چنددستگاهی

- [x] تصویب الزام محصولی Local-first و چندکاربره/چنددستگاهی در ADR-0007.
- [x] تعریف تفاوت local draft، local commit، pending sync، server accepted، conflict و rejected.
- [x] تعریف عملیات push/pull قابل تکرار و resumable و cursor پایدار.
- [x] تعریف سیاست عدم استفاده از last-write-wins برای اسناد حسابداری.
- [x] تعریف offline grant امضاشده، محدود به tenant/actor/device/permission و دارای انقضا.
- [x] پیاده‌سازی قرارداد Application برای grant و verifier امضای Ed25519 در Infrastructure.
- [x] تعریف registry دستگاه و تاریخچه append-only عملیات sync در سمت سرور.
- [x] ایجاد endpointهای اولیه enrollment و دریافت عملیات/خواندن تغییرات sync؛ این بخش هنوز end-to-end production-ready نیست.
- [x] تعریف مسیر pending validation و تصمیم نهایی append-only برای پذیرش/تعارض/رد در معماری سرور.
- [ ] تکمیل صدور grant از سمت سرور، تمدید، ابطال و مدیریت چرخه عمر آن.
- [ ] تکمیل اعتبارسنجی نهایی سمت سرور با decrypt، اجرای Domain validation و ثبت نتیجه accepted/conflict/rejected.
- [ ] تکمیل مدیریت dependency و ترتیب push عملیات.
- [ ] تکمیل retry/backoff/jitter، بازیابی پس از قطع پردازش و مدیریت خطاهای موقت.
- [ ] تکمیل سیاست conflict resolution و رابط کاربری حل تعارض بدون حذف تاریخچه.
- [ ] تکمیل سازگاری نسخه schema عملیات و سیاست ارتقای کلاینت‌های قدیمی.
- [ ] تکمیل تست چنددستگاهی برای duplicate delivery، پاسخ خارج از ترتیب، قطع شبکه، restart و clock skew.
- [ ] تکمیل تست tenant isolation و revocation هنگام اتصال مجدد.
- [ ] اثبات همگام‌سازی کامل در سناریوی واقعی چند کاربر و چند دستگاه.

## 8. مرز Rust، WebAssembly و PWA

- [x] تعیین مسئولیت Rust برای Domain، Application، قواعد حسابداری، محاسبات دقیق و مرجع authoritative سمت سرور.
- [x] تعیین مسئولیت React/TypeScript برای Presentation و APIهای بومی مرورگر (IndexedDB، WebCrypto و Service Worker).
- [x] ثبت سیاست استفاده محدود و هدفمند از WebAssembly برای اجرای مشترک منطق محاسباتی Domain؛ WASM جایگزین مرورگر، ذخیره‌سازی، رمزنگاری یا مجوزدهی سرور نیست.
- [x] انتخاب Argon2id برای نمونه اولیه محدود WASM به‌عنوان use case مشخص KDF؛ این انتخاب صرفاً برای ارزیابی چرخه عمر کلید PWA است، نه انتقال Domain یا رمزنگاری AES-GCM به WASM.
- [x] افزودن build target بهینه `wasm32-unknown-unknown` و تولید browser glue با `wasm-bindgen-cli` در CI؛ artifact مرورگری `accounting-kdf-browser` تولید و در CI روی SHA `3beff39ffc9c2604c05fda3875a31dc3bf399ab7` با موفقیت بارگذاری شد.
- [ ] افزودن typed TypeScript adapter و اجرای KDF در Web Worker؛ glue تولیدشده هنوز به PWA متصل نشده است.
- [ ] native/WASM parity واقعی، اجرای مرورگری، benchmark موبایل و review امنیتی.

سند معماری: [rust-wasm-pwa-boundary.md](architecture/rust-wasm-pwa-boundary.md). این سند تصمیم معماری است و به معنی وجود frontend یا WASM اجرایی نیست.

## 8. ذخیره‌سازی محلی و امنیت داده آفلاین

**تصمیم پلتفرم (2027-01-01):** هدف کلاینت PWA است. IndexedDB + WebCrypto جهت معماری مرورگر تصویب شده، اما تا زمان پیاده‌سازی و آزمون، قابلیت انجام‌شده محسوب نمی‌شود. آداپتور SQLite فعلی مستقیماً آداپتور PWA نیست.

- [x] ایجاد crate مستقل `accounting-local-store`.
- [x] ایجاد آداپتور اولیه SQLite با WAL و اتصال محدود به یک connection.
- [x] فعال‌سازی durability با `synchronous=FULL` و `secure_delete`.
- [x] پیاده‌سازی ذخیره محلی revision و Outbox در یک تراکنش اتمیک.
- [x] پیاده‌سازی persistence و بازیابی draft و تخصیص sequence دستگاه.
- [x] پیاده‌سازی cursor pull و نگهداری تاریخچه revision برای مسیرهای موجود.
- [x] پیاده‌سازی رمزنگاری payload با AES-256-GCM و اتصال احراز هویت‌شده به tenant/device/operation.
- [x] پیاده‌سازی بسته‌بندی کلید محلی با Argon2id و AES-GCM.
- [x] پیاده‌سازی هویت و امضای عملیات دستگاه با Ed25519.
- [x] اجرای integrity check هنگام بازشدن مسیر استاندارد اتصال SQLite؛ خرابی به‌صورت fail-closed رد می‌شود.
- [x] افزودن checkpoint کنترل‌شده WAL برای آماده‌سازی backup.
- [x] افزودن تست ماندگاری سند و Outbox پس از بستن و بازگشایی store.
- [x] تعیین پلتفرم هدف محصول: PWA نصب‌پذیر؛ استفاده روی دسکتاپ و موبایل از طریق مرورگرهای پشتیبانی‌شده است، نه برنامه‌های native مستقل.
- [x] تصویب جهت معماری ذخیره‌سازی PWA در ADR: IndexedDB برای داده محلی تراکنشی و WebCrypto برای رمزنگاری authenticated تمام رکوردها و metadata حساس؛ پیاده‌سازی هنوز انجام نشده است.
- [x] ایجاد پایه اولیه آداپتور مرورگری IndexedDB مستقل از Rust/Application؛ نوشتن revision رمزنگاری‌شده و outbox رمزنگاری‌شده در یک تراکنش read-write اتمیک (دامنه اولیه؛ نه adapter کامل production).
- [ ] تکمیل رمزنگاری تمام رکوردها، metadata و indexهای حساس و طراحی leakage-reviewed برای جست‌وجو؛ AES-GCM اولیه برای payloadهای revision/outbox و AAD متصل به tenant/device/record/schema/purpose ایجاد شده، اما indexها و همه metadataها هنوز پوشش کامل ندارند.
- [ ] پیاده‌سازی Service Worker برای نصب، cache نسخه‌دار application shell و cold-start آفلاین؛ داده حسابداری حساس نباید در Cache API جایگزین store رمزنگاری‌شده شود.
- [ ] طراحی و پیاده‌سازی key lifecycle مرورگر: generation، unlock، wrapping، persistence، recovery، rotation، lock/logout و device replacement.
- [x] افزودن prototype اولیه envelope نسخه‌دار DEK/KEK در PWA: wrapping با AES-256-GCM، AAD متصل به tenant/device/envelope/purpose، ثبت salt و پارامترهای KDF و import کلید فعال به‌صورت non-extractable؛ تست round-trip و رد tampering/context mismatch اضافه شده است.
- [x] افزودن object store نسخه ۲ برای نگهداری envelope رمز‌شده DEK در IndexedDB، همراه با upgrade از schema نسخه ۱ و تست write/read/delete؛ شناسه envelope opaque است و tenant/device در metadata ذخیره نمی‌شوند.
- [x] افزودن orchestration اولیه enrollment/unlock برای اتصال KDF Worker به DEK envelope؛ salt تازه هنگام enrollment تولید و همان salt برای مشتق‌سازی KEK و envelope استفاده می‌شود؛ تست wrong-passphrase و context mismatch اضافه شده است.
این موارد prototype هستند و هنوز KDF policy، orchestration، recovery، rotation و review امنیتی باز هستند.
- [ ] پیاده‌سازی مدیریت quota، درخواست persistent storage، eviction، private browsing، multi-tab coordination و interrupted writes.
- [ ] طراحی و پیاده‌سازی backup رمزنگاری‌شده و restore اعتبارسنجی‌شده/اتمیک مخصوص PWA.
- [x] حذف مسیر عمومی `from_pool` و accessor عمومی `pool()` تا مصرف‌کننده نتواند store را با pool فاقد initialization/integrity check بسازد یا مستقیماً از مرز store عبور کند.
- [ ] طراحی و پیاده‌سازی key lifecycle: تولید، unlock، نگهداری امن، چرخش، بازیابی و انتقال دستگاه.
- [ ] اتصال کلیدها به OS keystore/secure enclave یا سازوکار امن متناسب با پلتفرم.
- [ ] تعریف سیاست گذرواژه/credential مقاوم در برابر brute-force آفلاین؛ PIN کوتاه به‌تنهایی کافی نیست.
- [x] افزودن نسخه schema محلی با `PRAGMA user_version` و migration اولیه تراکنشی از دیتابیس‌های legacy بدون نسخه؛ نسخه‌های آینده ناشناخته fail-closed رد می‌شوند. تست حفظ داده در adoption و رد نسخه آینده اضافه شده است.
- [ ] افزودن migrationهای نسخه‌دار بعدی همراه با آزمون upgrade از هر نسخه پشتیبانی‌شده و سیاست rollback/backup قبل از migration.
- [ ] پیاده‌سازی backup رمزنگاری‌شده، سازگار با WAL، نسخه‌دار و integrity/authenticity-checked.
- [ ] پیاده‌سازی restore اتمیک، اعتبارسنجی قبل از جایگزینی، جلوگیری از overwrite مخرب و rollback.
- [x] افزودن تست‌های tamper برای ciphertext، salt، nonce و fingerprint در بسته‌بندی DEK؛ همچنین رد device اشتباه و envelope ناقص. این تست‌ها نوشته شده‌اند و نتیجه CI commit جدید هنوز باید بررسی شود.
- [ ] افزودن تست wrong-key، crash، corruption، disk-full، restore و key recovery.
- [ ] ارزیابی zeroization و نگهداری امن کلید در حافظه.
- [ ] اثبات دوام داده در شرایط واقعی هر پلتفرم؛ WAL و secure_delete معادل full-database encryption یا backup نیستند.

## 9. رابط کاربری و تجربه کاربری

- [x] مستندسازی مرز معماری Presentation و Application در [presentation-boundary-and-ui-contract.md](architecture/presentation-boundary-and-ui-contract.md).
- [x] ایجاد سند مرجع و زنده طراحی [PRESENTATION.md](../ui-spec/PRESENTATION.md).
- [x] ثبت صفحات و قابلیت‌هایی که قرارداد واقعی Domain/Application دارند.
- [x] تفکیک قابلیت‌های فعلی از ماژول‌های آینده Hesab2 که هنوز قرارداد مقصد ندارند.
- [x] ثبت اصول فارسی‌محور، RTL، تاریخ جلالی، مبلغ دقیق و وضعیت‌های آفلاین در مشخصات UI.
- [x] تعیین PWA به‌عنوان پلتفرم محصول؛ دسکتاپ و موبایل از طریق PWA واکنش‌گرا و مرورگرهای پشتیبانی‌شده پوشش داده می‌شوند.
- [ ] انتخاب چارچوب frontend.
- [ ] تعریف design tokens و سیستم کامپوننت قابل استفاده مجدد.
- [ ] پیاده‌سازی shell، navigation، session و workspace بر اساس قراردادها.
- [ ] پیاده‌سازی صفحات Chart of Accounts، Journal، Trial Balance و Financial Statements.
- [ ] پیاده‌سازی صفحات Party Reconciliation و Offline/Sync Monitor.
- [ ] پیاده‌سازی حالت‌های loading، empty، error، permission denied، conflict و success.
- [ ] پیاده‌سازی تجربه آفلاین و نمایش دقیق تفاوت ثبت محلی و پذیرش مرکزی.
- [ ] افزودن تست دسترس‌پذیری، keyboard navigation، RTL و visual regression.
- [ ] به‌روزرسانی `ui-spec/PRESENTATION.md` هم‌زمان با هر قابلیت واقعی جدید؛ مشخصات نباید از قراردادهای واقعی جلوتر برود.

## 10. برابری قابلیت‌ها با Hesab2 و توسعه ERP

موارد زیر در ماتریس مهاجرت شناسایی شده‌اند؛ شناسایی آن‌ها به معنی پیاده‌سازی نیست. برای هر مورد ابتدا رفتار منبع استخراج، سپس مدل Domain، قرارداد Application، persistence/API، تست parity و در نهایت UI ساخته شود.

- [ ] شرکت، workspace، سال مالی و تنظیمات پایه.
- [ ] تکمیل چرخه حساب‌ها، سطوح تفصیلی و import/export.
- [ ] تکمیل اسناد، انواع سند، پیوست، کپی، برگشت و گردش تأیید.
- [ ] دفتر معین/تفصیلی، گزارش‌های حساب و خروجی‌ها.
- [ ] بستن سال مالی، افتتاحیه، اختتامیه و سود انباشته.
- [ ] اشخاص، مشتریان، تأمین‌کنندگان، اعتبار و صورت‌حساب اشخاص.
- [ ] فاکتور فروش، پیش‌فاکتور، برگشت فروش، تخفیف، مالیات و خروجی‌های قانونی.
- [ ] فاکتور خرید، برگشت خرید و اثرات حسابداری/انبار.
- [ ] کالا، خدمات، واحدها، بارکد و کاتالوگ.
- [ ] انبارها، رسید/حواله، انتقال، انبارگردانی و کاردکس.
- [ ] بهای تمام‌شده، FIFO، سریال، بچ و ردیابی کالا.
- [ ] خزانه‌داری، صندوق، بانک، POS و تنخواه.
- [ ] چک‌های دریافتی/پرداختی و چرخه وضعیت آن‌ها.
- [ ] مغایرت‌گیری بانکی، وام و اقساط.
- [ ] دارایی ثابت، استهلاک و واگذاری.
- [ ] ارزها، نرخ‌ها، تسعیر و سود/زیان ارزی.
- [ ] حقوق و دستمزد، کارکنان و خروجی‌های قانونی.
- [ ] خرید و تدارکات، RFQ، سفارش خرید و مقایسه پیشنهادها.
- [ ] مراکز هزینه، بودجه و پروژه‌ها.
- [ ] تولید، BOM، مواد اولیه، کالای در جریان ساخت و پیمانکاری.
- [ ] گزارش‌های مدیریتی، داشبوردهای ممیزی و تشخیص ناهنجاری.
- [ ] سایر قابلیت‌های ثبت‌شده در ماتریس parity، از جمله import/export، چاپ، اعلان، audit و ابزارهای سازمانی.

## 11. کیفیت، امنیت و آماده‌سازی انتشار

- [x] خطای Clippy مربوط به lint مربوط به manual_range_contains در commit `91b70fed2b68971b58fbf907a4dc092f16428430` اصلاح شده است.
- [x] اجرای CI پس از اصلاح Clippy: [Run 53106606957](https://github.com/mehranbakhtarani-gif/Billion-RUST/actions/runs/53106606957) روی commit `91b70fed2b68971b58fbf907a4dc092f16428430` با نتیجه success کامل شد. این نتیجه مربوط به همان SHA است و به commitهای بعدی تعمیم داده نمی‌شود.
- [x] اجرای CI برای تست‌های tamper بسته‌بندی کلید در commit `e3498783c347e5feeeb40ec8cef943e82c751a7b`؛ اجرای بعدی روی HEAD مستنداتی `50e6041968980f33230fafb0b9f0e26c781b14c3` نیز در [Run 53107657411](https://github.com/mehranbakhtarani-gif/Billion-RUST/actions/runs/53107657411) با نتیجه success کامل شد.
- [x] اجرای CI اختصاصی PWA پس از اضافه‌شدن workflow؛ type-check و تست‌ها روی commit `b57c8a8e3bb2b1ff15228f3720289e015aed0989` در [Push Run 53108188754](https://github.com/mehranbakhtarani-gif/Billion-RUST/actions/runs/53108188754) و [PR Run 53108194119](https://github.com/mehranbakhtarani-gif/Billion-RUST/actions/runs/53108194119) با نتیجه success کامل شدند. Rust checks همان SHA هنگام ثبت این سطر هنوز در حال اجرا بودند.
- [ ] افزودن coverage هدفمند برای تمام قواعد Domain و مسیرهای حساس.
- [ ] افزودن تست end-to-end از API تا PostgreSQL با role محدود برای تمام commandها.
- [ ] افزودن تست end-to-end آفلاین از ثبت محلی تا پذیرش مرکزی و pull نتیجه.
- [ ] افزودن تست‌های بار، هم‌زمانی، بازیابی و fault injection.
- [ ] انجام threat modeling و بازبینی امنیتی مستقل برای کلاینت، ذخیره محلی، sync و API.
- [ ] تکمیل observability و runbookهای پشتیبانی/بازیابی.
- [ ] تعریف سیاست نسخه‌بندی، انتشار، ارتقای کلاینت و سازگاری عقب‌رو.
- [ ] تهیه برنامه مهاجرت داده از Hesab2 با reconciliation و گزارش کنترل.
- [ ] انجام UAT با سناریوهای واقعی حسابداری و تأیید مالک محصول.
- [ ] تأیید نهایی امنیت، صحت مالی، backup/restore و offline recovery پیش از production.

---

## 12. وضعیت فعلی و گام بعدی

**وضعیت ثبت‌شده در این نسخه**

- هسته Domain، بخش عمده Application، زیرساخت PostgreSQL، API اولیه، OIDC verifier، Server runtime و بخش اولیه local store پیاده‌سازی شده‌اند.
- Rust Push و PR CI روی HEAD `3beff39ffc9c2604c05fda3875a31dc3bf399ab7` موفق شدند؛ PWA PR CI همان SHA نیز موفق شد. Rust CI شامل build بهینه WASM، تولید binding مرورگر با `wasm-bindgen-cli`، artifact upload و تست‌های PostgreSQL/offline است. اجرای بعدی برای commit اصلاح metadata `5a854a6a943ba15b9fff83d42704a373a12414e6` هنوز در حال اجراست.
- PR شماره 1 باز و Draft است و هنوز نباید merge شود.
- Local store اکنون schema version 1 و مسیر adoption تراکنشی از schema قدیمیِ بدون نسخه دارد؛ migrationهای بعدی و سیاست rollback هنوز تکمیل نشده‌اند. رمزنگاری کامل فایل پایگاه داده، مدیریت کامل کلید و backup/restore همچنان پیاده‌سازی نشده‌اند.
- پیاده‌سازی کامل sync چنددستگاهی و پذیرش نهایی سمت سرور هنوز تمام نشده است.
- frontend اجرایی هنوز ساخته نشده است؛ فعلاً قرارداد و مشخصات طراحی وجود دارد.
- پلتفرم محصول مشخص شده است: PWA نصب‌پذیر. پایه اولیه browser storage در `apps/pwa` ایجاد شده؛ shell رابط کاربری، Service Worker، چرخه عمر کلید، backup/restore و offline production readiness همچنان پیاده‌سازی نشده‌اند.

**گام بعدی پیشنهادی**

1. دریافت نتیجه کامل CI پس از اصلاح Clippy و رفع هر خطای احتمالی باقی‌مانده.
2. تکمیل قرارداد browser storage/key provider مستقل از Application و بازبینی threat model مخصوص PWA.
3. تکمیل adapter IndexedDB با تست‌های crash/quota/multi-tab و سیاست migration.
4. تکمیل رمزنگاری metadata/indexها، nonce lifecycle و key lifecycle شامل recovery و rotation.
5. پیاده‌سازی Service Worker برای offline shell، update coordination و تست cold-start بدون شبکه.
6. طراحی و پیاده‌سازی encrypted backup/restore و سپس آزمون end-to-end آفلاین تا پذیرش مرکزی.
7. پس از تثبیت قراردادهای هر قابلیت، به‌روزرسانی همین Roadmap و `ui-spec/PRESENTATION.md`.

## 13. سوابق تغییر این Roadmap

| تاریخ | تغییر |
|---|---|
| 2027-01-01 | ایجاد نسخه اولیه Roadmap بر اساس تاریخچه PR، کد شاخه کاری، اسناد مهاجرت و نتیجه CI روی HEAD ثبت‌شده. |
| 2027-01-01 | حذف مسیرهای عمومی دسترسی مستقیم به SQLite pool؛ افزودن schema version 1 و migration تراکنشی برای دیتابیس‌های legacy بدون نسخه؛ افزودن تست حفظ داده و رد نسخه schema ناشناخته. اجرای CI اولیه در Clippy شکست خورد و lint مربوطه در commit `91b70fed2b68971b58fbf907a4dc092f16428430` اصلاح شد؛ اجرای مجدد هنوز در حال انجام است. |
| 2027-01-01 | تعیین PWA به‌عنوان پلتفرم محصول؛ تصویب IndexedDB + WebCrypto و هم‌راستاسازی ADR ذخیره‌سازی، معماری offline-first و UI spec. این تصمیم معماری است و پیاده‌سازی PWA هنوز انجام نشده است. |
| 2027-01-01 | افزودن آزمون‌های tamper و envelope-malformation برای بسته‌بندی کلید DEK، شامل دست‌کاری ciphertext، salt، nonce و fingerprint و کنترل tenant/device؛ CI برای commit جدید در انتظار نتیجه است. |


## 14. پایه اولیه ذخیره‌سازی مرورگری PWA

- [x] ایجاد پکیج مستقل TypeScript در `apps/pwa`؛ بدون وابستگی به React، Rust Domain یا Rust Application.
- [x] ایجاد primitive رمزنگاری WebCrypto AES-256-GCM با کلید non-extractable و AAD شامل tenant، device، شناسه opaque رکورد، schema version و purpose.
- [x] ایجاد IndexedDB object store با شناسه‌های opaque و envelope رمزنگاری‌شده؛ شناسه‌های tenant/device و business metadata به‌صورت plaintext ذخیره نمی‌شوند.
- [x] رمزنگاری revision و outbox پیش از بازکردن تراکنش و ثبت هر دو در یک تراکنش read-write؛ از await کردن WebCrypto داخل تراکنش IndexedDB اجتناب شده است.
- [x] افزودن تست round-trip، بررسی عدم افشای متن/شناسه‌ها در رکورد خام، رد دستکاری ciphertext/AAD و رد کلید extractable.
- [x] افزودن workflow مستقل GitHub Actions برای type-check و تست‌های PWA.
- [x] اجرای workflow جدید PWA روی commit اصلاح‌شده؛ اجرای type-check و تست‌ها در Push Run 53108188754 و PR Run 53108194119 موفق شد. خطای ناسازگاری نوع Node WebCrypto با Browser Crypto در تست‌ها اصلاح شد.
- [ ] تکمیل key lifecycle، nonce lifecycle و سیاست restore/key rotation؛ nonce تصادفی ۹۶ بیتی فعلی به‌تنهایی تضمین کافی برای production در حجم بالا نیست.
- [ ] تکمیل metadata/index encryption، multi-tab coordination، quota/eviction، migration، backup/restore و Service Worker.

این مرحله فقط پایه persistence مرورگر است و به معنی آماده‌بودن PWA، رمزنگاری کامل metadata یا پشتیبانی production از کار آفلاین نیست. چون قرارداد و رفتار صفحه‌ای UI تغییر نکرده، `ui-spec/PRESENTATION.md` در این مرحله عمداً تغییر نکرده است.

| تاریخ | تغییر |
|---|---|
| 2027-01-01 | ایجاد پایه اولیه PWA browser persistence در `apps/pwa`: AES-GCM envelope، AAD وابسته به tenant/device/record/schema/purpose، IndexedDB و commit اتمیک revision + outbox، تست‌های اولیه و workflow مستقل PWA. UI spec بدون تغییر ماند چون قرارداد صفحه/گردش‌کار تغییر نکرد. |

| 2027-01-01 | اصلاح تست‌های PWA برای استفاده از نوع استاندارد Browser Crypto؛ خطای type-check اولیه رفع شد و workflow اختصاصی PWA در push و PR با نتیجه success کامل شد. Rust checks همان HEAD هنگام ثبت این به‌روزرسانی جداگانه در حال اجرا بود. |

## 15. چرخه عمر کلید PWA — طراحی پیشنهادی

- [x] بررسی پیاده‌سازی فعلی AES-GCM و envelope بومی Argon2id؛ مشخص شد helper فعلی PWA فقط کلید non-extractable تولید می‌کند و key vault یا unlock نیست.
- [x] ثبت ADR پیشنهادی `docs/architecture/adr-pwa-key-lifecycle.md` شامل سلسله‌مراتب DEK/KEK، AAD، passphrase policy، lock/unlock، recovery، rotation، nonce lifecycle و threat model مربوط به XSS و same-origin.
- [x] بررسی مرز Rust/WASM: Argon2id یک use case محدود و واقعی برای prototype احتمالی WASM است؛ AES-GCM و مدیریت CryptoKey باید در WebCrypto باقی بمانند.
- [ ] انتخاب و بازبینی امنیتی KDF مرورگر؛ گزینهٔ reuse Argon2id موجود از طریق crate خالص Rust و WASM محدود باید با یک پیاده‌سازی مرورگری audit‌شده مقایسه شود.
- [ ] تعیین سیاست passphrase و نسخه‌بندی envelope؛ حداقل چهار کاراکتر در native v1 نباید به‌عنوان سیاست جدید PWA کپی شود.
- [ ] تعیین recovery و device replacement بدون master key پنهان یا نگهداری plaintext key روی سرور.
- [ ] پیاده‌سازی و آزمون lock/unlock، key rotation، tenant switching، logout و multi-tab.
- [ ] طراحی و اثبات nonce uniqueness در multi-tab، crash، restore و backup؛ nonce تصادفی فعلی به‌تنهایی production-ready محسوب نمی‌شود.

این ADR در وضعیت Proposed است؛ در این مرحله هیچ key vault، passphrase wrapping یا recovery پیاده‌سازی نشده است. وضعیت UI تغییر نکرده و `ui-spec/PRESENTATION.md` عمداً دست‌نخورده باقی مانده است.

| تاریخ | تغییر |
|---|---|
| 2027-01-01 | ثبت طرح پیشنهادی چرخه عمر کلید PWA و threat model؛ تصمیم KDF، recovery و پیاده‌سازی تا تکمیل prototype و بازبینی امنیتی باز مانده است. |


## 16. نمونه اولیه KDF برای PWA — 2027-01-01

- [x] جداسازی Argon2id در crate مستقل `crates/accounting-kdf` بدون وابستگی به SQLx، SQLite، filesystem یا RNG.
- [x] استفاده از RustCrypto Argon2 نسخه ثابت `0.5.3` با همان پارامترهای native فعلی (19 MiB، دو iteration، یک lane) صرفاً برای آزمایش parity؛ این پارامترها هنوز سیاست production نیستند.
- [x] تعریف ورودی KDF به‌صورت byteهای صریح passphrase و salt شانزده‌بایتی؛ crate هیچ trim، Unicode normalization یا تبدیل رقم ضمنی انجام نمی‌دهد.
- [x] افزودن خروجی ۳۲ بایتی با wrapper بومی Zeroizing و bridge محدود WASM؛ تولید salt، AES-GCM، wrapping و CryptoKey همچنان مسئولیت WebCrypto هستند.
- [x] افزودن known-answer test با خروجی مرجع libargon2 و آزمون رد طول‌های نامعتبر ورودی.
- [x] افزودن مرحله CI برای نصب target مرورگر و اجرای `cargo check -p accounting-kdf --target wasm32-unknown-unknown`.
- [x] تأیید build واقعی WASM و تولید browser bindings در Rust Push و PR CI روی commit `3beff39ffc9c2604c05fda3875a31dc3bf399ab7`؛ هر دو موفق شدند.
- [ ] اجرای native/WASM parity واقعی، benchmark حافظه/زمان روی موبایل‌های پشتیبانی‌شده و بررسی memory clearing داخلی Argon2.
- [ ] مقایسه کامل با `hash-wasm` و گزینه‌های مرورگری دیگر، شامل audit مستقل، زنجیره ساخت، اندازه artifact و رفتار worker/offline.
- [ ] تصمیم نهایی KDF و پارامترهای نسخه‌دار؛ ADR چرخه عمر کلید همچنان Proposed است و key vault یا unlock پیاده‌سازی نشده است.

این prototype فقط feasibility و قابلیت build هدف WASM را بررسی می‌کند؛ به معنی پذیرش امنیتی، آماده‌بودن PWA یا مجاز بودن استفاده production نیست. چون هیچ صفحه، فیلد یا گردش‌کار UI تغییر نکرده، `ui-spec/PRESENTATION.md` عمداً تغییر نکرده است.


### KDF WASM secret-buffer handling and artifact build — 2027-01-01

- [x] اصلاح bridge مرورگر: ورودی passphrase به‌صورت `Vec<u8>` مالک‌شده وارد Rust می‌شود و نسخهٔ WASM با `Zeroizing` پاک‌سازی best-effort می‌شود.
- [x] خروجی KDF در حافظهٔ Rust با `Zeroizing` نگهداری می‌شود؛ bridge فقط یک `Uint8Array` متعلق به JavaScript برمی‌گرداند تا کلید Rust پس از کپی پاک شود.
- [x] مسئولیت پاک‌سازی آرایهٔ JavaScript پس از import به WebCrypto همچنان بر عهدهٔ caller است؛ این پاک‌سازی تضمین حذف همهٔ کپی‌های runtime نیست.
- [x] CI از `cargo check` به build واقعی release برای `wasm32-unknown-unknown` ارتقا یافت، اندازهٔ خام و gzip را گزارش می‌کند و فایل WASM را به‌عنوان artifact نگه می‌دارد.
- [ ] اجرای مرورگری واقعی از طریق glue تولیدشدهٔ wasm-bindgen، Web Worker و تست round-trip با WebCrypto هنوز انجام نشده است؛ در حال حاضر artifact فقط در CI ساخته می‌شود و در PWA bundle/runtime ادغام نشده است.
- [ ] اندازه و latency روی دستگاه‌های موبایل واقعی هنوز اندازه‌گیری نشده است.


## 17. مرز ارتباطی KDF در Web Worker — 2027-01-01

- [x] افزودن قرارداد پیام typed برای درخواست Argon2id و پاسخ موفق/ناموفق در `apps/pwa/src/kdf-worker-protocol.ts`.
- [x] افزودن `KdfWorkerClient` با انتقال کپی‌های مستقل password/salt، اعتبارسنجی خروجی ۳۲ بایتی، مدیریت خطا و رد درخواست‌های درحال‌انتظار هنگام بسته‌شدن Worker.
- [x] افزودن تست‌های واحد برای انتقال buffer، حفظ buffer caller، اعتبارسنجی ورودی/پاسخ و خطا/بسته‌شدن Worker.
- [ ] ایجاد Worker entry point و ادغام glue تولیدشدهٔ wasm-bindgen با bundler.
- [ ] import کردن خروجی KDF در WebCrypto و انجام wrapping کلید داخل مسیر امن؛ هیچ کلید مشتق‌شده‌ای نباید به main thread برگردد.
- [ ] اجرای تست مرورگری واقعی، native/WASM parity و benchmark روی موبایل.
- [ ] تکمیل چرخه عمر کلید، recovery، rotation و بررسی امنیتی مستقل.

این commit فقط مرز typed ارتباطی را فراهم می‌کند؛ Worker اجرایی و اتصال KDF هنوز پیاده‌سازی نشده‌اند. چون رفتار صفحه یا گردش‌کار کاربر تغییر نکرده، `ui-spec/PRESENTATION.md` تغییر نکرده است.

**اعتبارسنجی وضعیت مخزن در این بازبینی:** روی HEAD قبلی `5f55210d558b820fa455f5555f0d64a43b34d809`، Rust PR و PWA PR CI با موفقیت تکمیل شدند؛ Rust Push CI نیز هنگام بررسی هنوز در حال اجرا بود. `Cargo.lock` در ریشه مخزن وجود ندارد. PR #1 همچنان باز و Draft است؛ `main` دست‌نخورده باقی مانده است.


## 18. اجرای KDF در Web Worker و واردسازی KEK به WebCrypto — 2027-01-01

- [x] افزودن Worker entry point برای بارگذاری glue تولیدشدهٔ wasm-bindgen و اجرای Argon2id خارج از main thread.
- [x] انتقال passphrase و salt به‌صورت ArrayBuffer قابل انتقال؛ Worker کپی‌های دریافتی و خروجی موقت را best-effort پاک می‌کند.
- [x] واردسازی خروجی Argon2id در WebCrypto به‌صورت AES-GCM CryptoKey غیرقابل استخراج.
- [x] بازگرداندن CryptoKey به‌جای خروجی خام KDF به main thread.
- [x] مقاوم‌سازی اعتبارسنجی پاسخ Worker در برابر metadata ناقص یا `usages` نامعتبر برای CryptoKey؛ افزودن آزمون رگرسیون.
- [x] افزودن factory مبتنی بر module Worker و bundling با Vite.
- [x] افزودن build مرحله WASM به PWA CI قبل از type-check، تست و bundling.
- [x] افزودن browser integration test با Chromium برای اجرای WASM Argon2id در module Worker، انتقال CryptoKey غیرقابل‌استخراج، round-trip رمزنگاری AES-GCM و رد کلید مشتق‌شده از salt متفاوت؛ اجرای آن در PWA CI.
- [ ] تست parity native/WASM در CI با همان known-answer.
- [ ] benchmark زمان و حافظه روی دستگاه‌های موبایل و مرورگرهای هدف.
- [ ] پیاده‌سازی DEK generation/wrapping و envelope versioned با AAD.
- [ ] تکمیل lock/unlock، recovery، rotation، multi-tab و nonce lifecycle.
- [ ] بازبینی امنیتی مستقل؛ ADR چرخه عمر کلید همچنان Proposed است.

این مرحله فقط KDF و import کلید KEK را در Worker پیاده‌سازی می‌کند؛ کلید DEK هنوز ساخته و wrap نمی‌شود. بنابراین قابلیت unlock یا key vault کامل محسوب نمی‌شود. قرارداد UI تغییری نکرده و `ui-spec/PRESENTATION.md` بدون تغییر باقی می‌ماند.


## 19. تکمیل تنظیمات تست مرورگری PWA — 2027-01-01

- [x] افزودن `baseURL` به تنظیمات Playwright تا مسیرهای نسبی `page.goto` به آدرس سرور Vite نگاشت شوند.
- [x] حفظ webServer موجود و اجرای تست Chromium از طریق سرور توسعهٔ محلی Vite.
- [ ] اجرای مجدد PWA CI و تأیید تست واقعی KDF WASM/Worker و WebCrypto؛ تا دریافت نتیجهٔ موفق، این بخش از اعتبارسنجی باز است.

این اصلاح فقط پیکربندی تست است و صفحه، فیلد یا گردش‌کار محصول را تغییر نمی‌دهد؛ بنابراین `ui-spec/PRESENTATION.md` عمداً دست‌نخورده باقی مانده است.


## 20. نشست کلید رمزنگاری PWA — prototype

- [x] ایجاد `WorkspaceKeySession` با وضعیت‌های صریح locked/unlocking/unlocked و نگهداری صرفاً handle کلید DEK غیرقابل‌استخراج در حافظه.
- [x] افزودن قفل صریح که دسترسی جدید به کلید را می‌بندد و reference فعال را حذف می‌کند.
- [x] افزودن generation token برای بی‌اعتبارکردن unlockهای دیررس پس از lock یا شروع unlock جدید.
- [x] افزودن تست برای دسترسی در حالت قفل، قفل حین unlock و رقابت دو درخواست unlock.
- [ ] اتصال نشست به lifecycle واقعی برنامه، عملیات رمزنگاری و logout/tenant switch؛ قفل فعلی عملیات آغازشده‌ای را که قبلاً key handle گرفته‌اند لغو نمی‌کند.
- [ ] طراحی و تست هماهنگی قفل بین تب‌ها، idle timeout، recovery، rotation و nonce lifecycle.
- [ ] اجرای PWA CI روی تغییر جدید و تکمیل security review؛ این prototype production-ready نیست.

این تغییر API داخلی مدیریت کلید را اضافه می‌کند اما صفحه یا گردش‌کار UI را تغییر نمی‌دهد؛ بنابراین `ui-spec/PRESENTATION.md` عمداً دست‌نخورده باقی مانده است.


## 21. هماهنگی قفل کلید بین تب‌های PWA — prototype

- [x] افزودن `WorkspaceKeyTabCoordinator` مبتنی بر BroadcastChannel برای انتشار رویداد قفل بین تب‌های یک workspace.
- [x] محدودکردن پیام به نسخه و نوع رویداد قفل؛ هیچ CryptoKey، passphrase، KEK، DEK یا شناسه tenant/user در پیام ارسال نمی‌شود.
- [x] اعتبارسنجی پیام و نادیده‌گرفتن پیام‌های malformed، ناشناخته یا غیرقفل.
- [x] استفاده از شناسه opaque اعتبارسنجی‌شده برای نام کانال و افزودن امکان dispose/close.
- [x] افزودن تست دو تب، انتشار قفل، پیام نامعتبر، نام کانال و dispose.
- [ ] اتصال تمام مسیرهای lock برنامه به coordinator؛ فراخوانی مستقیم `WorkspaceKeySession.lock()` به‌تنهایی به تب‌های دیگر اطلاع نمی‌دهد.
- [ ] طراحی و تست هماهنگی unlock، رفتار تب suspend/crash، عملیات در حال اجرا و بازیابی پس از قطع کانال.
- [ ] اجرای PWA CI روی این تغییر و تکمیل security review؛ BroadcastChannel تضمین تحویل و مرز امنیتی نیست.

این قابلیت فقط هماهنگی داخلی نشست را اضافه می‌کند و صفحه یا گردش‌کار UI را تغییر نمی‌دهد؛ بنابراین `ui-spec/PRESENTATION.md` عمداً دست‌نخورده باقی مانده است.


## 22. نشست عملیات رمزنگاری و بی‌اعتبارسازی هنگام قفل — prototype

- [x] افزودن WorkspaceKeySession.withKey() برای اجرای عملیات با lease وابسته به generation نشست؛ عملیات جدید در حالت locked پذیرفته نمی‌شود.
- [x] افزودن AbortSignal برای لغو همکارانهٔ عملیات ثبت‌شده هنگام lock و پاک‌کردن registry عملیات فعال.
- [x] ردکردن نتیجهٔ عملیات در صورت lock، تعویض کلید یا تغییر generation پیش از تکمیل عملیات.
- [x] افزودن تست برای abort شدن lease فعال، رد نتیجهٔ دیررس و رد lease جدید در حالت قفل.
- [ ] انتقال تمام مسیرهای رمزنگاری و persistence به withKey()؛ مسیرهای قدیمی که getKey() را نگه می‌دارند همچنان می‌توانند از handle قبلی استفاده کنند.
- [ ] اطمینان از اینکه callbackهای مصرف‌کننده پس از abort هیچ write/side effect غیرقابل‌بازگشتی را commit نمی‌کنند؛ WebCrypto آغازشده قابل لغو اجباری نیست.
- [ ] اتصال قفل به lifecycle واقعی برنامه، logout و tenant switch و تست browser-level برای قفل هم‌زمان چند تب.
- [ ] تکمیل security review؛ این lease لغو همکارانه است و تضمین hard revocation یا zeroization نمی‌دهد.

این تغییر قرارداد داخلی نشست کلید را گسترش می‌دهد، اما صفحه یا گردش‌کار UI را تغییر نمی‌دهد؛ بنابراین ui-spec/PRESENTATION.md عمداً دست‌نخورده باقی مانده است.


## 23. نشست‌محور کردن ثبت آفلاین در IndexedDB — prototype

- [x] افزودن `commitRevisionAndOutboxWithSession()` برای گرفتن کلید از lease نشست به‌جای دریافت مستقیم DEK از caller.
- [x] انتقال AbortSignal نشست به مسیر رمزنگاری و بررسی قفل پس از پایان WebCrypto و پیش از ایجاد تراکنش.
- [x] اتصال abort نشست به تراکنش IndexedDB؛ در صورت قفل پیش از تکمیل، تراکنش revision و outbox لغو می‌شود.
- [x] افزودن تست رگرسیون برای قفل حین رمزنگاری و اثبات عدم ذخیره هیچ‌یک از دو رکورد.
- [ ] انتقال read/decrypt، ذخیره/حذف envelope و تمام مسیرهای دیگر به API نشست‌محور؛ متد legacy دریافت‌کنندهٔ CryptoKey همچنان برای سازگاری موجود است.
- [ ] اتصال lock coordinator به چرخه عمر واقعی PWA، logout و tenant switch.
- [ ] تست browser-level برای قفل بین تب‌ها و raceهای transaction completion؛ این prototype hard revocation در برابر same-origin compromise را تضمین نمی‌کند.

این تغییر لایهٔ persistence داخلی را گسترش می‌دهد و UI یا گردش‌کار صفحه را تغییر نمی‌دهد؛ بنابراین `ui-spec/PRESENTATION.md` بدون تغییر باقی می‌ماند.


### تکمیل مسیر خواندن محلی با نشست کلید

- [x] افزودن `readDecryptedWithSession()` برای رمزگشایی رکورد با DEK دریافتی فقط از lease نشست.
- [x] رد خواندن رمزگشایی‌شده در حالت locked و رد نتیجهٔ دیررس با منطق generation نشست.
- [x] افزودن تست خواندن موفق در نشست فعال و رد خواندن پس از قفل.
- [ ] حذف استفادهٔ عملیاتی از APIهای خام کلید در callerها و اتصال همهٔ read/writeهای محافظت‌شده به نشست.

## 24. Session-bound PWA local-store API hardening
- Restricted the raw-CryptoKey revision/outbox commit primitive to the IndexedDB adapter's private implementation; application callers must use `commitRevisionAndOutboxWithSession` and its revocable workspace-session lease.
- Migrated the local-store persistence test to commit and decrypt through `WorkspaceKeySession`; ciphertext-at-rest assertions remain in place.
- This slice does not introduce an application runtime or UI bootstrap: the PWA package currently exposes persistence/security primitives, so lifecycle wiring remains pending until a real application composition root exists.
- Validation for commit `8126c9bccddad317141117e511419823b2f726bb` is pending GitHub Actions; do not treat this slice as CI-validated until both Rust and PWA checks complete successfully.
- Remaining: audit every external consumer before removing compatibility key access, wire lock/tab coordination into the eventual app lifecycle, and complete browser integration/security review.
- No UI contract changed; `ui-spec/PRESENTATION.md` remains unchanged.

## 25. Workspace session key-handle encapsulation
- Made the raw active-key accessor private to `WorkspaceKeySession`; external consumers must perform protected work through `withKey` leases.
- Session reactivation now aborts outstanding leases before installing a replacement DEK, preventing old-key operations from continuing as if they belonged to the new active session.
- Added regression coverage for reactivation abort and migrated session tests away from the raw accessor.
- GitHub Actions validation for this slice is pending; no completion claim until Rust and PWA checks pass.
- Remaining: replace direct `activate` use with the eventual application lifecycle where appropriate; integrate tab coordinator into real app lifecycle; browser integration/security review.
- No UI contract changed; `ui-spec/PRESENTATION.md` remains unchanged.


## 26. ابطال leaseهای فعال هنگام شروع unlock جدید — prototype
- [x] شروع فرایند unlock، تمام leaseهای عملیات کلید قبلی را فوراً با AbortSignal باطل می‌کند؛ دیگر لازم نیست تا پایان KDF منتظر بمانند.
- [x] generation نشست پیش از شروع عملیات مشتق‌سازی افزایش می‌یابد؛ نتیجهٔ عملیات قبلی حتی اگر دیرتر تکمیل شود پذیرفته نمی‌شود.
- [x] افزودن تست رگرسیون برای abort فوری lease، رد نتیجهٔ دیررس و فعال‌شدن نشست فقط پس از تکمیل unlock جدید.
- [ ] تست raceهای ترکیبی lock/unlock/reactivate در مرورگر واقعی و اتصال به lifecycle برنامه.
- [ ] تکمیل بررسی امنیتی؛ abort همکارانه جایگزین لغو اجباری WebCrypto یا تضمین zeroization نیست.
- UI تغییری ندارد؛ `ui-spec/PRESENTATION.md` دست‌نخورده باقی می‌ماند.


## 27. اتصال خواندن IndexedDB به lease نشست از ابتدای عملیات — prototype
- [x] انتقال دریافت ciphertext به داخل `WorkspaceKeySession.withKey()`؛ خواندن و رمزگشایی اکنون به همان generation و همان DEK متصل می‌مانند.
- [x] بررسی AbortSignal پس از پایان درخواست IndexedDB و پیش از شروع WebCrypto؛ قفل یا تعویض کلید در حین read، عملیات را بی‌اعتبار می‌کند.
- [x] افزودن تست race برای تعویض DEK در زمان خواندن و رد نتیجهٔ متعلق به نشست قبلی.
- [ ] افزودن تست browser-level برای تب‌های واقعی، lock/unlock هم‌زمان و رفتار درخواست‌های IDB در حال اجرا.
- [ ] بررسی کامل lifecycle و security review؛ عملیات I/O در حال اجرا ممکن است کامل شود، اما نتیجهٔ lease باطل‌شده پذیرفته نمی‌شود.
- UI تغییری ندارد؛ `ui-spec/PRESENTATION.md` دست‌نخورده باقی می‌ماند.


## 28. یکپارچه‌سازی ذخیره و فعال‌سازی کلید workspace در PWA — prototype

- [x] افزودن `addKeyEnvelopeIfAbsent()` با عملیات IndexedDB `add` تا مسیر enrollment نتواند envelope موجود را ناخواسته بازنویسی کند.
- [x] افزودن `WorkspaceKeyLifecycle.createAndActivate()`؛ DEK فقط پس از تکمیل موفق تراکنش ذخیره envelope فعال می‌شود.
- [x] قفل محلی و انتشار رویداد قفل به تب‌های دیگر، پیش از فعال‌سازی DEK جدید انجام می‌شود.
- [x] در صورت supersede شدن یا شکست فعال‌سازی پس از persistence، حذف envelope تازه‌ساخته‌شده به‌صورت best-effort انجام می‌شود؛ شکست cleanup صریح گزارش می‌شود.
- [x] افزودن `unlockFromStore()` برای خواندن envelope ذخیره‌شده و بازکردن نشست از طریق مسیر احراز اصالت موجود؛ envelope مفقود یا passphrase اشتباه نشست را باز نمی‌کند.
- [x] افزودن تست برای ترتیب persist-before-activate، عدم overwrite، lock حین persistence، unlock موفق/ناموفق و نبود envelope.
- [ ] اجرای PWA CI روی HEAD جدید و بررسی نتیجهٔ واقعی تست‌ها.
- [ ] اتصال lifecycle به composition root واقعی برنامه، logout، tenant switch و تمام مسیرهای قفل؛ فعلاً این یک API زیرساختی است و UI/runtime bootstrap اضافه نشده است.
- [ ] تکمیل recovery، rotation، passphrase policy، nonce lifecycle، تست مرورگری چندتب و بررسی امنیتی مستقل.
- UI تغییری ندارد؛ `ui-spec/PRESENTATION.md` دست‌نخورده باقی می‌ماند.

## 29. هم‌ترازسازی مستندات PWA با وضعیت واقعی پیاده‌سازی

- [x] اصلاح README پکیج PWA برای ثبت قابلیت‌های واقعی envelope، IndexedDB، session، tab coordinator و `WorkspaceKeyLifecycle`.
- [x] شفاف‌سازی اینکه `apps/pwa` فعلاً زیرساخت مرورگری است، نه اپلیکیشن React کامل؛ composition root، ورود/خروج، انتخاب tenant و Service Worker هنوز وجود ندارند.
- [x] ثبت قرارداد اتصال آینده: همهٔ مسیرهای lock/logout/tenant-switch باید از `WorkspaceKeyLifecycle.lock()` یا coordinator اجباری عبور کنند؛ envelope هنگام logout عادی حذف نمی‌شود.
- [x] ثبت نتیجهٔ موفق PWA CI شماره 53175123973 و Rust CI شماره 53175179111.
- [ ] ایجاد composition root واقعی و اتصال آن به bootstrap، logout، tenant switch و dispose منابع Worker/IndexedDB/BroadcastChannel.
- [ ] افزودن تست‌های مرورگری واقعی برای lock هم‌زمان چندتب و جابه‌جایی workspace؛ تست فعلی browser CI اجرای Worker را پوشش می‌دهد، نه همهٔ سناریوهای key lifecycle.
- UI تغییری ندارد؛ `ui-spec/PRESENTATION.md` دست‌نخورده باقی می‌ماند.


## 30. Composition root زیرساخت رمزنگاری و ذخیره‌سازی PWA — prototype

- [x] افزودن `createWorkspacePwaRuntime()` برای ساخت هماهنگ IndexedDB store، KDF Worker، WorkspaceKeySession، BroadcastChannel coordinator و WorkspaceKeyLifecycle.
- [x] محدودکردن سطح نشست قابل‌دسترسی caller به `WorkspaceKeySessionLease`؛ فعال‌سازی و قفل کلید از طریق runtime انجام می‌شود.
- [x] افزودن facade برای enrollment، unlock، lock و dispose؛ dispose نشست را قفل، پیام قفل را منتشر، Worker را terminate و IndexedDB را می‌بندد.
- [x] پاک‌سازی منابع ساخته‌شده در صورت شکست ایجاد Worker یا کانال.
- [x] افزودن تست ترکیبی برای ساخت runtime، persist/unlock، قفل، dispose و مسیر شکست initialization.
- [x] اتصال پیام lock دریافتی از تب دیگر به generation مربوط به lifecycle؛ enrollment در حال persistence نیز با lock بین‌تب supersede و envelope تازه‌اش cleanup می‌شود.
- [x] مستندسازی قرارداد scope opaque مشترک بین تب‌های یک workspace؛ شناسه tenant/user یا داده محرمانه نباید در نام کانال قرار گیرد.
- [x] اجرای PWA CI روی commit `52e51e1395d856d3ff67a3f12d182c64e9810c7e` موفق بود؛ check، unit tests، Playwright و build همگی موفق شدند (Run 53183032560).
- [ ] اتصال runtime به اپلیکیشن میزبان واقعی: احراز هویت، logout، تغییر tenant/workspace، navigation و Service Worker هنوز در PWA وجود ندارند.
- [ ] افزودن تست مرورگر واقعی برای دو تب مجزا و قفل workspace در تب دیگر؛ تست فعلی composition از کانال fake استفاده می‌کند.
- [ ] تکمیل passphrase policy، recovery، rotation، nonce lifecycle، backup/restore، metadata/index encryption و بررسی امنیتی مستقل.
- UI تغییری ندارد؛ `ui-spec/PRESENTATION.md` دست‌نخورده باقی می‌ماند.


## 31. تست مرورگری واقعی هماهنگی قفل workspace بین دو تب — prototype

- [x] افزودن صفحهٔ harness مرورگری که در هر tab یک نشست مستقل و یک BroadcastChannel واقعی می‌سازد.
- [x] افزودن Playwright test با دو page مستقل در یک BrowserContext؛ قفل از تب اول باید نشست تب دوم را نیز locked کند.
- [x] اجرای PWA CI شامل TypeScript check، unit tests، تست Chromium و build روی commit `cdfd30abe21db3ac1817f888f754422dce625216` موفق شد؛ Run [53183924080](https://github.com/mehranbakhtarani-gif/Billion-RUST/actions/runs/53183924080).
- [x] اجرای Rust CI روی PR همین commit موفق شد؛ fmt، workspace tests، Clippy، WASM، PostgreSQL migration و تست‌های restricted-role همگی سبز بودند؛ Run [53183924171](https://github.com/mehranbakhtarani-gif/Billion-RUST/actions/runs/53183924171).
- [ ] پوشش lock/unlock race، tab suspend/crash و اتصال مسیرهای logout و tenant switch در اپلیکیشن میزبان.
- [ ] تکمیل security review؛ BroadcastChannel ابزار هماهنگی same-origin است، نه مرز احراز هویت یا تضمین تحویل پیام.
- UI محصول تغییری ندارد؛ harness صرفاً ابزار تست است و `ui-spec/PRESENTATION.md` دست‌نخورده باقی می‌ماند.


## 32. پوشش چرخهٔ قفل/بازکردن و ابطال عملیات بین‌تبری — prototype

- [x] گسترش harness مرورگر برای بازکردن مجدد نشست با DEK غیرقابل‌استخراج و مشاهدهٔ وضعیت واقعی هر tab.
- [x] افزودن تست Chromium برای lock بین‌تبری، unlock محلی پس از lock و انتشار lock بعدی به تمام تب‌ها.
- [x] افزودن تست Chromium برای ابطال یک عملیات محافظت‌شدهٔ درحال‌اجرا پس از دریافت lock از تب دیگر.
- [x] اجرای PWA CI شامل TypeScript check، unit tests، تست‌های Chromium و build روی commit `1f608c7cb144561e6a197e7db9189c7560d67e82` موفق شد؛ Run [53185979108](https://github.com/mehranbakhtarani-gif/Billion-RUST/actions/runs/53185979108).
- [x] اجرای Rust CI روی همین commit موفق شد؛ Run [53185979208](https://github.com/mehranbakhtarani-gif/Billion-RUST/actions/runs/53185979208).
- [ ] تست tab suspend/crash و تضمین‌های محدودیت تحویل BroadcastChannel؛ تست حاضر فقط تب‌های فعال و same-origin را پوشش می‌دهد.
- [ ] اتصال به logout، تغییر tenant/workspace و bootstrap برنامهٔ میزبان پس از ایجاد واقعی آن‌ها.
- UI محصول تغییری ندارد؛ harness فقط ابزار تست است و `ui-spec/PRESENTATION.md` بدون تغییر می‌ماند.


## 33. Fail-closed کردن KDF Worker پس از خطای runtime یا پروتکل — در انتظار CI

- [x] خطای runtime، خطای deserialize پیام و پاسخ malformed را terminal در نظر بگیر؛ Worker معیوب terminate و listenerها حذف می‌شوند.
- [x] تمام درخواست‌های در انتظار با خطای مشخص reject می‌شوند و درخواست‌های بعدی پیش از dispatch رد می‌شوند.
- [x] تست‌های واحد برای runtime failure، messageerror، پاسخ نامعتبر، terminate و عدم dispatch مجدد اضافه شد.
- [ ] اجرای PWA و Rust CI روی commit جدید و بررسی نتیجهٔ واقعی.
- [ ] بررسی رفتار retry در سطح runtime: ایجاد Worker جدید فقط از composition root و پس از پاک‌سازی درخواست قبلی مجاز باشد.
- این تغییر زیرساختی است و UI محصول را تغییر نمی‌دهد؛ `ui-spec/PRESENTATION.md` دست‌نخورده باقی می‌ماند.


## 34. بازیابی امن KDF Worker در سطح composition root — در انتظار CI

- [x] به‌جای نگه‌داشتن Worker معیوب در طول عمر workspace، برای هر derivation یک Worker مستقل ساخته می‌شود.
- [x] Worker پس از موفقیت یا شکست derivation در `finally` بسته می‌شود؛ retry خودکار و پنهان انجام نمی‌شود.
- [x] تلاش مجدد کاربر از مسیر عادی، Worker تازه می‌سازد؛ خطای derivation اول به‌عنوان موفقیت یا retry پنهان نمی‌شود.
- [x] تست ساخت Worker مجزا برای create/unlock، بسته‌شدن Worker و بازیابی در تلاش بعدی اضافه شد.
- [ ] اجرای PWA و Rust CI روی commit جدید و بررسی نتیجهٔ واقعی.
- [ ] سنجش هزینهٔ ساخت Worker مجزا و در صورت نیاز طراحی pool محدود با health state صریح؛ reuse Worker خراب ممنوع است.
- UI محصول تغییری ندارد؛ `ui-spec/PRESENTATION.md` دست‌نخورده باقی می‌ماند.



## 35. طراحی چرخش امن DEK و بازیابی پس از crash — تصمیم معماری پیشنهادی

- [x] تفکیک صریح KEK rewrap از DEK rotation؛ تغییر passphrase/KDF نباید بی‌دلیل داده‌های حسابداری را دوباره رمزنگاری کند.
- [x] ثبت محدودیت فعلی: AAD رکوردها هنوز key-generation را bind نمی‌کند و schema فعلی برای نگهداری هم‌زمان نسل قدیم/جدید کافی نیست.
- [x] افزودن ADR برای staged migration، manifest و تعویض اتمیک active-generation، نگهداری rollback material و بازیابی crash.
- [x] تعریف الزام پوشش تمام رکوردها، revisionها، outbox، metadata/indexها، quota exhaustion و تست crash injection.
- [ ] بازبینی مستقل امنیتی ADR و تأیید مدل قفل/lease بین‌تبری پیش از پیاده‌سازی.
- [ ] طراحی و پیاده‌سازی جداگانه KEK rewrap با salt/nonce تازه و تست عدم تغییر ciphertext رکوردها.
- [ ] طراحی نسخه‌بندی key-generation در record AAD و IndexedDB schema، همراه compatibility reader.
- [ ] پیاده‌سازی staged DEK rotation و تست اتمیک بودن cutover، rollback و garbage collection.
- [ ] تکمیل nonce allocation، backup/restore و تست مرورگر واقعی پیش از هر ادعای production readiness.

ADR: docs/architecture/adr-pwa-dek-rotation.md
این مرحله صرفاً تصمیم معماری پیشنهادی است؛ هیچ کد چرخش کلید یا مهاجرت داده در این مرحله پیاده‌سازی نشده است. UI محصول تغییر نکرده و ui-spec/PRESENTATION.md دست‌نخورده باقی می‌ماند.



## 36. پیاده‌سازی primitive و orchestration رمزنگاری KEK Rewrap — در انتظار CI

- [x] افزودن `rewrapWrappedDek()` برای بازکردن envelope با KEK فعلی و بسته‌بندی همان DEK با KEK جدید؛ plaintext DEK فقط داخل تابع است و در خروجی افشا نمی‌شود.
- [x] تولید salt و nonce تازه برای envelope جدید؛ envelope قدیمی immutable باقی می‌ماند و پارامترهای نسخه/KDF حفظ می‌شوند.
- [x] افزودن `rewrapWorkspaceKey()` برای اعتبارسنجی هر دو passphrase و مشتق‌سازی KEK قدیمی/جدید از saltهای مربوط.
- [x] تست حفظ هویت DEK، بازشدن با گذرواژهٔ جدید، رد گذرواژهٔ قدیمی روی envelope جدید، رد context/passphrase اشتباه و عدم تغییر envelope قبلی.
- [ ] اجرای PWA و Rust CI روی commit جدید و بررسی نتیجهٔ واقعی.
- [x] افزودن `replaceKeyEnvelopeIfMatches()` با تراکنش read-write و مقایسهٔ تمام فیلدها/بایت‌های envelope؛ rewrap هم‌زمان نمی‌تواند envelope تازه‌تر را بی‌صدا overwrite کند.
- [x] اتصال rewrap به `WorkspaceKeyLifecycle.rewrapFromStore()`؛ workspace پیش از عملیات قفل و به تب‌های دیگر اعلام می‌شود و پس از موفقیت همچنان locked می‌ماند تا unlock با گذرواژهٔ جدید انجام شود.
- [x] افزودن API به `WorkspacePwaRuntime` و export عمومی primitive/vault.
- [x] افزودن تست حفظ DEK و ciphertext رکورد، رد گذرواژهٔ قبلی، رد passphrase نادرست و جلوگیری از overwrite با expected envelope قدیمی.
- [ ] اجرای PWA و Rust CI روی commit جدید و بررسی نتیجهٔ واقعی.
- [x] افزودن harness و تست Playwright دو تب واقعی برای آغاز هم‌زمان rewrap، قفل بین‌تبری و اعتبارسنجی اینکه دقیقاً یک passphrase از میان نسخهٔ قدیمی و دو نسخهٔ پیشنهادی envelope نهایی را باز می‌کند؛ نتیجهٔ CI این commit هنوز باید بررسی شود.
- [ ] بررسی مستقل nonce lifecycle، KDF production parameters و امنیت چرخهٔ گذرواژه پیش از production.

این مرحله primitive، orchestration، تعویض اتمیک envelope در IndexedDB و اتصال runtime را اضافه می‌کند؛ تست مرورگر چندتب واقعی و بررسی امنیتی مستقل هنوز باقی است. UI محصول تغییری نکرده و `ui-spec/PRESENTATION.md` دست‌نخورده باقی می‌ماند.


## 37. آزمون رقابت هم‌زمان KEK Rewrap در دو تب واقعی — در انتظار CI

- [x] افزودن harness مرورگری متصل به runtime واقعی PWA، IndexedDB مشترک و BroadcastChannel واقعی.
- [x] هماهنگ‌کردن شروع دو عملیات rewrap از دو تب با barrier مستقل تست، بدون فرض ترتیب رسیدن رویدادهای آماده‌بودن.
- [x] بررسی قفل‌شدن هر دو نشست پس از رقابت و اطمینان از اینکه envelope نهایی فقط با یکی از سه گذرواژهٔ قدیمی/جدید قابل بازشدن است.
- [x] اجرای PWA CI شامل Chromium و Rust CI روی commit کد `06d436449c9042a19be2e11537268fe139027d7a`؛ هر دو موفق شدند: [PWA #53202948818](https://github.com/mehranbakhtarani-gif/Billion-RUST/actions/runs/53202948818) و [Rust #53202948784](https://github.com/mehranbakhtarani-gif/Billion-RUST/actions/runs/53202948784).
- [x] تست مرورگری دو تب و تست‌های Rust بدون شکست اجرا شدند؛ مورد شکست نیازمند اصلاح وجود نداشت.

این تست رفتار رقابت را در Chromium و با runtime واقعی بررسی می‌کند؛ به‌تنهایی جایگزین آزمون چندمرورگری، tab suspend/crash، quota exhaustion یا بازبینی مستقل رمزنگاری نیست. UI محصول تغییر نکرده و `ui-spec/PRESENTATION.md` دست‌نخورده باقی می‌ماند.


## 38. طراحی چرخه عمر nonce برای AES-GCM در PWA — سند پیشنهادی

- [x] بازبینی مسیر فعلی nonce در `apps/pwa/src/crypto.ts` و `apps/pwa/src/key-envelope.ts`.
- [x] ثبت ریسک استفاده از nonce تصادفی ۹۶ بیتی بدون allocator پایدار و کنترل تعداد استفاده به‌ازای هر DEK.
- [x] ثبت طرح پیشنهادی nonce با prefix تصادفی ۳۲ بیتی و شمارندهٔ یکنواخت ۶۴ بیتی، تخصیص اتمیک در IndexedDB و سیاست fail-closed برای rollback/restore.
- [x] تفکیک قواعد nonce مربوط به رمزنگاری رکوردها و wrapping کلید.
- [ ] بازبینی مستقل رمزنگاری و تصویب پارامترها، بودجهٔ استفاده و قالب metadata.
- [ ] نسخه‌بندی schema و پیاده‌سازی allocator پایدار nonce در IndexedDB.
- [ ] افزودن تست چندتب، crash/reopen، transaction abort، counter exhaustion و restore/rollback.
- [ ] مهاجرت امن رکوردهای prototype بدون استفادهٔ مجدد از DEK با nonce state نامعلوم.

سند معماری: [adr-pwa-aes-gcm-nonce-lifecycle.md](architecture/adr-pwa-aes-gcm-nonce-lifecycle.md). این مرحله فعلاً طراحی است؛ تولید nonce در کد همچنان تصادفی و prototype-only است و تا تکمیل allocator و بازبینی مستقل نباید production-safe تلقی شود. UI محصول تغییر نکرده و `ui-spec/PRESENTATION.md` دست‌نخورده باقی می‌ماند.


اعتبارسنجی زیرمرحله ۳۷: PWA CI شماره 53202948818 و Rust CI شماره 53202948784 روی commit کد `06d436449c9042a19be2e11537268fe139027d7a` موفق شدند. سند زیرمرحله ۳۸ و این به‌روزرسانی ROADMAP صرفاً مستنداتی هستند؛ برای commitهای مستنداتی اخیر اجرای CI جدیدی در GitHub گزارش نشده است.


## 39. پیاده‌سازی prototype تخصیص‌دهندهٔ پایدار nonce در IndexedDB

- [x] ارتقای schema محلی از نسخهٔ ۲ به ۳ و افزودن object store مستقل `nonce_state`.
- [x] افزودن namespace درج‌شونده با prefix تصادفی ۳۲ بیتی و شمارندهٔ یکنواخت ۶۴ بیتی.
- [x] تخصیص اتمیک در تراکنش read-write؛ مقدار nonce فقط پس از commit تراکنش به caller تحویل داده می‌شود.
- [x] ذخیرهٔ شمارنده به‌شکل decimal string canonical و رد حالت malformed یا exhausted؛ جلوگیری از wraparound.
- [x] تست دو اتصال مستقل IndexedDB، تخصیص‌های هم‌زمان، یکتایی counter، close/reopen، namespace مفقود، ایجاد تکراری و exhaustion.
- [x] اجرای PWA و Rust CI روی commit گسترش‌یافتهٔ تست‌های مرزی `9d06d90bc0eeac826c3bad899623e7bfc134a47d`؛ PWA run `53210235048` و Rust run `53210235043` هر دو موفق شدند.
- [ ] اتصال امن namespace به نسل DEK و AAD احراز هویت‌شده؛ قالب فعلی envelope v1 این metadata را پوشش نمی‌دهد.
- [ ] اتصال allocator به `encryptRecord()` و مسیر wrapping فقط پس از نسخه‌بندی envelope/record و طراحی مهاجرت سازگار.
- [ ] تست transaction abort/crash، rollback/restore، budget، مهاجرت و مرورگرهای واقعی.
- [ ] بازبینی مستقل رمزنگاری و تعیین سقف استفادهٔ مجاز هر DEK.

این allocator فعلاً primitive مستقل است و در مسیر رمزنگاری فعال نشده؛ بنابراین رمزنگاری فعلی همچنان prototype-only است و هیچ ادعای production readiness وجود ندارد. UI محصول تغییر نکرده و `ui-spec/PRESENTATION.md` دست‌نخورده باقی مانده است.


تکمیل تست‌های مرزی زیرمرحله ۳۹: تست gap پس از رزرو موفق و شکست رمزنگاری شبیه‌سازی‌شده، و تخصیص آخرین مقدار uint64 همراه با رد درخواست بعدی اضافه شد. CI برای commit این تست‌ها باید جداگانه بررسی شود.


## 40. طراحی اتصال احراز‌شدهٔ nonce namespace به نسل DEK و مهاجرت v1→v2

- [x] تأیید شد که allocator مستقل زیرمرحلهٔ ۳۹ نباید مستقیماً به DEK نسخهٔ ۱ متصل شود؛ nonceهای تصادفی قبلی ممکن است با فضای prefix/counter جدید هم‌پوشانی داشته باشند.
- [x] تعیین مرز مهاجرت امن بر پایهٔ DEK تازه، نه فعال‌سازی allocator روی DEK قدیمی.
- [x] تعریف descriptor تغییرناپذیر شامل generationId و prefix چهار‌بایتی و الزام احراز آن در AAD envelope نسخهٔ ۲.
- [x] تعیین سازگاری خواندن envelope/record نسخهٔ ۱ و الزام حفظ دقیق AAD قدیمی؛ نسخهٔ ۱ فقط برای خواندن و بدون تغییر معنای خاموش.
- [x] تعیین record envelope نسخهٔ ۲ با generationId در AAD و دسترسی به allocator از طریق capability محدود، نه nonce یا generation دلخواه caller.
- [x] تعیین توالی staged DEK rotation، رمزگذاری مجدد همهٔ revision/outbox/metadata، راستی‌آزمایی کامل و cutover اتمیک active-generation.
- [x] تعیین رفتار crash، quota failure، rollback/restore و ممنوعیت بازگشت نسل قدیمی به حالت writable پس از cutover.
- [x] تعیین اینکه KEK rewrap نسخهٔ ۲ باید descriptor و DEK را حفظ کند و nonce state را reset نکند.
- [ ] بازبینی مستقل رمزنگاری و تصویب descriptor/AAD، بودجهٔ invocation و سیاست restore.
- [ ] پیاده‌سازی envelope v2 و compatibility reader با تست tamper و mismatch.
- [ ] پیاده‌سازی record v2 و capability امن اتصال به allocator.
- [ ] پیاده‌سازی staged migration و cutover با crash/quota/restore fault injection و تست مرورگر واقعی.

سند تکمیلی: `docs/architecture/adr-pwa-aes-gcm-nonce-lifecycle.md`. این زیرمرحله فقط طراحی را روشن می‌کند؛ هیچ مسیر رمزنگاری فعال یا ادعای production readiness اضافه نشده است. UI محصول تغییر نکرده و `ui-spec/PRESENTATION.md` دست‌نخورده باقی می‌ماند.


اعتبارسنجی تکمیلی زیرمرحله ۳۹: پس از افزودن تست gap و مرز نهایی uint64، هر دو CI روی commit کد `9d06d90bc0eeac826c3bad899623e7bfc134a47d` با موفقیت پایان یافتند: PWA `53210235048` و Rust `53210235043`. تغییرات زیرمرحلهٔ ۴۰ مستنداتی‌اند و روی commit مستنداتی جدید CI جداگانه‌ای گزارش نشده است.


## 41. هم‌راستا کردن nonce namespace با prefix نسل DEK

- [x] حذف تولید مستقل prefix در IndexedDB allocator؛ `createNonceNamespace` اکنون prefix چهار‌بایتی descriptor نسل DEK را اجباری دریافت می‌کند.
- [x] رد prefix با طول نامعتبر پیش از شروع تراکنش و ذخیرهٔ کپی مستقل بایت‌ها.
- [x] افزودن تست برای رد طول نامعتبر و اثبات اینکه nonceهای تخصیص‌یافته دقیقاً prefix ورودی descriptor را حفظ می‌کنند.
- [ ] افزودن API descriptor نسل DEK و احراز generationId/prefix در AAD envelope نسخهٔ ۲.
- [ ] اتصال ساخت namespace به lifecycle ایجاد نسل جدید با عملیات crash-safe و insert-only.
- [ ] تست mismatch بین descriptor احراز‌شده و prefix ذخیره‌شده، و سناریوهای هم‌زمانی/بازیابی.
- [ ] اجرای PWA/Rust CI روی commitهای کد این زیرمرحله و ثبت نتیجهٔ واقعی.

این تغییر فقط قرارداد primitive را اصلاح می‌کند؛ هنوز envelope v2، record v2 یا اتصال allocator به مسیر رمزگذاری فعال نشده‌اند. رمزنگاری فعلی production-safe نیست و UI محصول تغییری نکرده است.

## 42. پیاده‌سازی envelope نسخهٔ ۲ و descriptor احراز‌شدهٔ نسل DEK

- [x] حفظ serialization دقیق AAD نسخهٔ ۱ برای سازگاری با envelopeهای ذخیره‌شده.
- [x] افزودن descriptor تغییرناپذیر شامل generationId تصادفی ۱۲۸ بیتی و noncePrefix چهار‌بایتی.
- [x] احراز هر دو فیلد descriptor در AAD نسخهٔ ۲ و رد شناسه/طول prefix نامعتبر.
- [x] افزودن API ساخت envelope v2 و unlock مشترک برای نسخه‌های ۱ و ۲.
- [x] حفظ descriptor و DEK در KEK rewrap نسخهٔ ۲؛ بدون reset یا تغییر nonce namespace.
- [x] گسترش مقایسهٔ compare-and-swap در IndexedDB برای مقایسهٔ generationId و noncePrefix.
- [x] افزودن تست tamper/mismatch descriptor، طول نامعتبر و حفظ descriptor پس از rewrap.
- [ ] اجرای PWA/Rust CI روی commitهای کد این زیرمرحله و ثبت نتیجهٔ واقعی.
- [ ] اتصال ایجاد descriptor و namespace در lifecycle با درج اتمیک و crash-safe.
- [ ] اعمال سیاست v1 read-only در تمام مسیرهای عمومی و افزودن تست سازگاری fixtureهای ذخیره‌شده.
- [ ] افزودن record envelope v2 و اتصال capability محدود به allocator؛ بدون فعال‌سازی روی DEKهای قدیمی.
- [ ] طراحی و اجرای staged DEK rotation و cutover پس از رمزگذاری مجدد و راستی‌آزمایی تمام داده‌ها.

این زیرمرحله فقط envelope کلید را نسخه‌بندی می‌کند؛ هنوز allocator به رمزنگاری رکوردها متصل نشده و مهاجرت داده یا production readiness انجام نشده است. UI محصول تغییری نکرده و `ui-spec/PRESENTATION.md` دست‌نخورده باقی می‌ماند.