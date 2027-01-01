# تقرير المراجعة النهائية لطلب الدمج (Draft PR) — H-TerminalRust v3.1.0

**التاريخ:** 2027-01-01 UTC
**المستودع:** `https://github.com/asydalwr/H-TerminalRust`
**الفرع المصدر:** `migration/rust-native-finalization`
**الفرع المستهدف:** `main` (`49f5d840c1f3357e00b9d37fe37bf9bc0cabfeb0` — لم يُعدَّل، ووسم `v3.0.0` سليم)
**وسم `v3.1.0`:** غير موجود (مؤجّل لحين مراجعة الكود والاختبارات اليدوية وموافقة المالك)
**الالتزام البرمجي المحقّق:** `33c2478d21513345c69820f512e2578b778ebcae` (`33c2478`)
**رأس PR المُتحقَّق منه عبر CI:** `c55e57f33a810a07a85be65f13deb10469e0fd23` (`c55e57f`)
**طلب الدمج:** [PR #1 (Draft)](https://github.com/asydalwr/H-TerminalRust/pull/1) — للمراجعة والتجربة اليدوية فقط (ليس اعتماداً للدمج أو الإصدار المستقر)
**تشغيل PR CI:** [53082440006](https://github.com/asydalwr/H-TerminalRust/actions/runs/53082440006) (`pull_request` — **SUCCESS** لجميع الوظائف الخمس؛ `Publish GitHub Release` بحالة `SKIPPED`)

---

## 1. ملخص التغييرات ومراجعة الفروقات

مقارنةً بـ`origin/main` (`49f5d84`) يضيف الفرع `17` التزاماً (`84 files changed, 13378 insertions(+), 1465 deletions(-)`):

- **تحويل كامل وأصيل إلى Rust** دون أي اعتماد إنتاجي على C# / `.NET` / WPF / Avalonia / NuGet.
- **حذف/تصفير البقايا:** `0` ملفات `.csproj` أو `.sln` أو `.cs` أو `nuget.config`، و`0` ملفات مؤقتة (`.log`/`.tmp`/`.bak`/`.env*`)، و`0` وحدات ماكرو `todo!()` أو `unimplemented!()` أو `dbg!()` داخل `crates/` و`tests/`.
- **فحص الأسرار والملفات الضخمة:** `0` أسرار أو مفاتيح API مكتشفة؛ أكبر الملفات هي `Cargo.lock` (`100 KB`) و`renderer.rs` (`155 KB`) ولقطات الشاشة الخمس (`99–131 KB` لكل لقطة).
- **فحص المسافات البيضاء (`git diff --check`):** لا توجد مشكلات في الكود؛ توجد فقط `6` أسطر توثيق Markdown قديمة (`docs/MIGRATION_RECOVERY_AUDIT.md:3-6` و`docs/ORIGINAL_PROJECT_AUDIT.md:3-4`) تنتهي بمسافتين متعمّدتين لكسر السطر في Markdown.
- **صلاحيات GitHub Actions:** مضبوطة بأقل صلاحية لازمة (`contents: read` عام، و`checks: write` فقط على `security-audit` لرفع تقرير RustSec، و`contents: write` فقط على `publish-release` المقيد بوسوم `v*`).

## 2. بنية المشروع (`Cargo.toml`, `resolver = "2"`, `edition = "2021"`, `MIT`)

| Crate | المسؤولية الأساسية |
| --- | --- |
| `hterminal-core` | الإعدادات، الترحيل من v2 مع نسخ `.bak`، السمات، التاريخ مع تصفية الأسرار، المسارات، الأمان، استعادة الجلسات |
| `hterminal-arabic` | تصنيف Unicode الموسّع، محرك BiDi (`UAX #9`) مع فصل المنطقي عن البصري، وتشكيل السياق العربي (`U+06C3`، `لا/لأ/لإ/لآ`) |
| `hterminal-engine` | محلل VT/ANSI/`OSC 8`/`OSC 52`، المخزن المؤقت، إعادة التدفق مع تتبع المؤشر (`resize_with_cursor`)، البحث، ترميز المدخلات وحارس اللصق |
| `hterminal-platform` | الطبقة الوحيدة التي تحتوي كتل `unsafe` (موثّقة بتعليقات `// SAFETY:`): ConPTY و`ChildJobObject` و`DwmSetWindowAttribute` و`RtlGetVersion` و`MessageBoxW` وRegistry/WSL على Windows؛ `IUTF8` و`kill` للمجموعة على Linux؛ وفتح الروابط الآمن |
| `hterminal-pty` | إدارة جلسات PTY عبر `portable-pty`، اكتشاف الأصداف، الإنهاء النظيف |
| `hterminal-plugins` | إضافات JSON تعريفية (API v1، حد 64 KB، رفض الروابط الرمزية وESC الخام، صلاحيات صريحة، وقائمة سماح SHA-256) |
| `hterminal-app` | الواجهة الرسومية بـ`winit` + `wgpu` + `cosmic-text` (تبويبات، تقسيم، لوحة أوامر ثنائية اللغة، إعدادات، بحث، `windows_subsystem = "windows"` في `release`، `WM_CLASS` على Linux) |

## 3. نتائج الاختبارات والمنصات

- **تشغيل PR #1 (`pull_request` على `c55e57f`): [53082440006](https://github.com/asydalwr/H-TerminalRust/actions/runs/53082440006)** — **SUCCESS** لجميع الوظائف الخمس (`Publish GitHub Release`: `SKIPPED`):
  - `Security Audit (Cargo.lock)` (`164375128402`): **`SUCCESS`** (`2m15s`)
  - `Linux x64` (`164375128436`): **`SUCCESS`** (`2m13s`)
  - `Linux ARM64` (`164375128504`): **`SUCCESS`** (`2m36s`)
  - `Windows x64` (`164375128245`): **`SUCCESS`** (`4m30s`)
  - `Windows ARM64` (`164375128416`): **`SUCCESS`** (`6m14s`)
  - `Publish GitHub Release` (`164377289048`): **`SKIPPED`** (لا يوجد وسم `v*`)
- **التشغيل المرافق (`push` على `c55e57f`): [53082436428](https://github.com/asydalwr/H-TerminalRust/actions/runs/53082436428)** — **SUCCESS** لجميع الوظائف الخمس (`Publish GitHub Release`: `SKIPPED`).
- **التشغيلان السابقان (تاريخي):** [53046918325](https://github.com/asydalwr/H-TerminalRust/actions/runs/53046918325) (`33c2478`) و[53047961882](https://github.com/asydalwr/H-TerminalRust/actions/runs/53047961882) (`eaaf26a`) — **SUCCESS**.

| المنصة | `fmt` / `clippy -D warnings` | `cargo test --workspace` | مصفوفة العربية (`arabic_matrix`) | فحص `.NET` / PE | الحالة |
| --- | --- | --- | --- | --- | --- |
| Linux `x86_64` (`ubuntu-latest`) | PASS | **60 passed, 0 failed, 1 ignored** | **20/20 PASS** | `ldd` نظيف (`DOTNET_FOUND=0`) | **SUCCESS** |
| Linux `ARM64` (`ubuntu-24.04-arm`) | PASS (`clippy`) | **60 passed, 0 failed, 1 ignored** | **20/20 PASS** | `ldd` نظيف | **SUCCESS** |
| Windows `x86_64` (`windows-latest`) | PASS | **59 passed, 0 failed, 1 ignored** (مع `windows_conpty_discovery_and_lifecycle`) | **20/20 PASS** | PE32+ `0x8664`، **Subsystem `2` (GUI)**، صفر DLLs مُدارة | **SUCCESS** |
| Windows `ARM64` (`windows-11-arm`) | PASS (`clippy`) | **59 passed, 0 failed, 1 ignored** (مع `windows_conpty_discovery_and_lifecycle`) | **20/20 PASS** | PE32+ `0xAA64`، **Subsystem `2` (GUI)**، صفر DLLs مُدارة | **SUCCESS** |

*(ملحوظة: اختبار `perf_bench` هو الاختبار الواحد المتجاهَل افتراضياً، وقد شُغِّل محلياً في وضع `release`.)*

## 4. نتائج الأمن

- **`rustsec/audit-check@v2` (PR #1 Job `164375128402`):** **SUCCESS** — **`0` ثغرات أمنية** (`advisory-count = 1,722`، `dependency-count = 410`، `last-commit = 1b4cf146bd6414dab203c41c203a025b7bf3ed59`، `last-updated = 2027-01-01T01:46:21+01:00`، `8` تحذيرات `unmaintained` غير مانعة). *(التشغيلان السابقان `164259688818` و`164263092345` سجّلا `1,720` تحذيراً على `2c08579b` و`0` ثغرات أيضاً.)*
- **فحص الحزم المسحوبة (`yanked`) في `Cargo.lock` الخاص بالمشروع:** `0` حزم مسحوبة من أصل `403` حزم مسجّلة على `index.crates.io` (`pin-project-lite 0.2.19`، `serde* 1.0.230`).
- **عزل `unsafe`:** محصور 100% في `hterminal-platform` (`linux.rs` سطرا `320`, `341`؛ `windows.rs` أسطر `86`, `89`, `128`, `183`, `186`, `202`, `241`, `405`, `445`, `512`).
- **حماية المدخلات والمثبت:** `PrivilegesRequired=lowest` في `installer/H-TerminalRust.iss`، رفض `OSC 52`، قائمة سماح `http/https` لـ`OSC 8`، حارس اللصق الثنائي اللغة، حظر الروابط الرمزية في الإضافات/الإعدادات/الجلسات، وعدم وجود قياسات عن بُعد (`telemetry_enabled = false`).
- **تفاصيل إضافية:** [`docs/SECURITY_AUDIT.md`](SECURITY_AUDIT.md).

## 5. نتائج الأداء (`release`, `rustc 1.100.0`, Linux `x86_64` VM)

| القياس | النتيجة النهائية (2026-12-31) |
| --- | ---: |
| `VT_ASCII_SGR` (`1.91 MiB`) | `15.57 MiB/s` (`0.122 s`) |
| `VT_ARABIC_UTF8` (`1.25 MiB`) | `11.64 MiB/s` (`0.107 s`) |
| `SCROLLBACK_SEARCH_10K` (`10,039` نتيجة) | `19.885 ms` |
| `RESIZE_REFLOW_20X` (مع تتبع المؤشر) | `585.851 ms` (`29.293 ms/resize`) |
| `ARABIC_BIDI_10K` | `122.614 ms` (`12.261 µs/line`) |
| `ARABIC_SHAPER_10K` | `61.348 ms` (`6.135 µs/line`) |
| `COSMIC_TEXT_ARABIC_1K` (`68,000` رمز مع `fonts-noto-core`) | `265.201 ms` (`265.202 µs/line`) |

*(زمن الإطار على GPU حقيقي، وذاكرة VRAM/RSS التفاعلية، وزمن ConPTY الفعلي **NOT TESTED** وتحتاج جهازاً حقيقياً.)*

## 6. نتائج التحقق البصري

تم التحقق البصري الحي للنسخة `release` داخل `Xvfb :97` (`1280×800×24`, X11) مع معالج البرمجيات `Mesa Lavapipe` وخطوط `fonts-noto-core`، وحُفظت 5 لقطات:
- [`docs/screenshots/linux_xvfb_arabic_qa.png`](screenshots/linux_xvfb_arabic_qa.png) — الترابط العربي، `لا/لأ/لإ/لآ`، التشكيل، العلامات القرآنية، المختلط، الإيموجي، زخارف SGR المحاذية، `OSC 8`، شريحة السمة كاملة.
- [`docs/screenshots/linux_xvfb_command_palette.png`](screenshots/linux_xvfb_command_palette.png) — لوحة الأوامر ثنائية اللغة.
- [`docs/screenshots/linux_xvfb_settings.png`](screenshots/linux_xvfb_settings.png) — نافذة الإعدادات الممركزة.
- [`docs/screenshots/linux_xvfb_search_arabic.png`](screenshots/linux_xvfb_search_arabic.png) — تمييز البحث الأصفر على `cargo` في سطر عربي مختلط.
- [`docs/screenshots/linux_xvfb_split_reflow.png`](screenshots/linux_xvfb_split_reflow.png) — التقسيم وإعادة التدفق عند `960×600` دون طمس الموجه.

> **توضيح جوهري:** التشغيل عبر **`Xvfb` + `Lavapipe` لا يعادل اختبار جلسة Wayland حقيقية أو بطاقة رسومية حقيقية (GPU) أو أسلوب إدخال IME أو سطح مكتب Windows**. هذه تبقى اختبارات يدوية مطلوبة قبل اعتماد الإصدار المستقر.

## 7. روابط وملفات Artifacts (`SHA-256`)

### تشغيل PR #1: [`53082440006`](https://github.com/asydalwr/H-TerminalRust/actions/runs/53082440006) (`c55e57f`, `pull_request`)
- `linux-release-assets`: [`18378198325`](https://github.com/asydalwr/H-TerminalRust/actions/runs/53082440006/artifacts/18378198325) (`14,991,301 B`)
- `linux-arm64-release-assets`: [`18377634517`](https://github.com/asydalwr/H-TerminalRust/actions/runs/53082440006/artifacts/18377634517) (`9,062,345 B`)
- `windows-release-assets`: [`18378627457`](https://github.com/asydalwr/H-TerminalRust/actions/runs/53082440006/artifacts/18378627457) (`14,001,414 B`)
- `windows-arm64-release-assets`: [`18379595048`](https://github.com/asydalwr/H-TerminalRust/actions/runs/53082440006/artifacts/18379595048) (`8,754,132 B`)

### التشغيل البرمجي المحقّق: [`53046918325`](https://github.com/asydalwr/H-TerminalRust/actions/runs/53046918325) (`33c2478`)
- `linux-release-assets`: [`18362994784`](https://github.com/asydalwr/H-TerminalRust/actions/runs/53046918325/artifacts/18362994784) (`14,990,477 B`)
- `linux-arm64-release-assets`: [`18363466652`](https://github.com/asydalwr/H-TerminalRust/actions/runs/53046918325/artifacts/18363466652) (`9,062,291 B`)
- `windows-release-assets`: [`18363342367`](https://github.com/asydalwr/H-TerminalRust/actions/runs/53046918325/artifacts/18363342367) (`14,001,425 B`)
- `windows-arm64-release-assets`: [`18363017902`](https://github.com/asydalwr/H-TerminalRust/actions/runs/53046918325/artifacts/18363017902) (`8,754,225 B`)

### أحدث تشغيل توثيقي: [`53047961882`](https://github.com/asydalwr/H-TerminalRust/actions/runs/53047961882) (`eaaf26a`)
- `linux-release-assets`: [`18364016581`](https://github.com/asydalwr/H-TerminalRust/actions/runs/53047961882/artifacts/18364016581) (`14,990,797 B`)
- `linux-arm64-release-assets`: [`18364680855`](https://github.com/asydalwr/H-TerminalRust/actions/runs/53047961882/artifacts/18364680855) (`9,058,447 B`)
- `windows-release-assets`: [`18362904529`](https://github.com/asydalwr/H-TerminalRust/actions/runs/53047961882/artifacts/18362904529) (`14,001,978 B`)
- `windows-arm64-release-assets`: [`18363099171`](https://github.com/asydalwr/H-TerminalRust/actions/runs/53047961882/artifacts/18363099171) (`8,754,126 B`)

| الملف | الحجم (`53046918325`) | SHA-256 (`53046918325`) | الحجم (`53047961882`) | SHA-256 (`53047961882`) |
| --- | ---: | --- | ---: | --- |
| `H-TerminalRust-3.1.0-linux-x86_64.deb` | `4,259,890 B` | `0651173b202f89b87faae7e647e0b1fa7cedcf2deac861b6885e50531bf7f44f` | `4,259,890 B` | `b41b5f4e3e2ffd23838cb801a5d94e604a4c12027254155a5c67cc902b875bbe` |
| `H-TerminalRust-3.1.0-linux-x86_64.AppImage` | `5,855,736 B` | `5d2206dc70e8552287e7c37b02a79118921a729cd375d5fc408722134d1378ab` | `5,855,736 B` | `8a18c684a80a9b4a1d9259a62e128a559968ac0a472da95f4dec57e15be4c5d3` |
| `H-TerminalRust-3.1.0-linux-x86_64.tar.gz` | `5,369,457 B` | `1fe73db834001476bb8591be90dff5cee42263bbf4c95907e200541faa007171` | `5,369,383 B` | `db8e9c8dbde68c174d51ecac8d67260130265fa3d03ad4b736a0ba4eea15e847` |
| `H-TerminalRust-3.1.0-linux-aarch64.deb` | `4,020,408 B` | `a41c9808ddbcc756fee22834d5a0e39e8d511198306b0f39c334f0bfd50794a5` | `4,016,608 B` | `92a338139fe8e3c23ff39eb75cbc2e213a840100a859ae9a86f179b76dbc1c86` |
| `H-TerminalRust-3.1.0-linux-aarch64.tar.gz` | `5,073,137 B` | `9e71abc3337fe15333c1270ec8a609fee57cbea177c9b8e9eac3b20035f6513f` | `5,073,137 B` | `a80c4e30dd272882a1c335d69618825e345ae04e6bd084c5e9a9e43252e038b4` |
| `H-TerminalRust.exe` | `10,825,728 B` | `728e3b4546724387ceb7065f410aefc5574c8289a5c802c333eed434f9381f56` | `10,825,728 B` | `08679bff5709a059a3ed1eb09cd03b14189ea2278136241bfcc6b1c3853921b1` |
| `H-TerminalRust-3.1.0-windows-x86_64.zip` | `4,643,813 B` | `3a6a543e653390f4cd2bb886ffe6c26daf5a51d8a4da2a890c7b64bd174245cd` | `4,643,814 B` | `122a4231d91eaffe77f241c7072fc8514196fbe21f4cf4d8d3ff36b00c7fa9a6` |
| `H-TerminalRustSetup.exe` | `5,300,047 B` | `2440d87f0e3216f2d86a365b997e4ef181cd9839477e3e62ff802e6b58637499` | `5,300,599 B` | `5e516f3eab8f017e2a74f3f084d929665c60c2372aecc60658c35969c4d8c613` |
| `H-TerminalRust-arm64.exe` | `9,553,408 B` | `b79728ab65368f8ce2d6c1801e949e01bdc69392c1bf503c9e58a59f117463ed` | `9,553,408 B` | `5d5288d81961c50b445bb998ee3fa8dae9d1862955c55480016d2449201e6865` |
| `H-TerminalRust-3.1.0-windows-arm64.zip` | `4,405,774 B` | `22ac5c783b07524a654da2bc6ef5469bfd0fbc3d8ec181cb924c34e88400152e` | `4,405,772 B` | `164231b49085693bcf3acf0b46b4ed679778f47a1636d726321878e34f638454` |

*(اختلاف SHA-256 بين التشغيلين طبيعي لعدم كون البناء bit-for-bit reproducible حالياً بسبب طوابع الأرشيف/الربط في `zip`/`tar`/PE/Inno.)*

## 8. تصنيف التحذيرات والمخاطر المتبقية

| # | التحذير / الملاحظة | المصدر | يخص المشروع أم أداة خارجية؟ | قابل للاستغلال / يؤثر في الأمان؟ | يمنع الإصدار؟ | الإجراء المقترح |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | إهمال `Node.js 20` مع فرض التشغيل على `Node.js 24` و`punycode`/`url.parse` (`DEP0040`/`DEP0169`) | `actions/checkout@v4`, `actions/upload-artifact@v4`, `rustsec/audit-check@v2` | أداة خارجية (GitHub Actions) | لا (يخص بنية CI فقط) | لا | ترقية الأفعال إلى إصداراتها الجديدة الداعمة لـNode 24 في PR صيانة لاحق |
| 2 | `AppStream upstream metadata is missing ... h-terminal-rust.appdata.xml` | `appimagetool` (continuous build 370) | اختلاف معيار بين أداة خارجية و`appstreamcli` | لا | لا | **الإبقاء على `<id>io.github.hayderfuad.HTerminalRust</id>` وملف `.metainfo.xml` الرسمي كما هو** (نسخ/إعادة تسمية إلى `h-terminal-rust.appdata.xml` يُفشل `appstreamcli validate-tree` بـ`metainfo-filename-cid-mismatch`). الحل النظيف لاحقاً: إعادة تسمية ملف `.desktop` في جميع الحزم إلى `io.github.hayderfuad.HTerminalRust.desktop` وتحديث `<launchable>` ليطابقه، فتوافق الأداتان معاً دون أي تحذير |
| 3 | تحذير `4` حزم مسحوبة (`serde* 1.0.229`, `pin-project-lite 0.2.17`) في سجل خطوة `Security Audit` | ملف `Cargo.lock` الداخلي لأداة `rustsec/audit-check@v2` أثناء بنائها | أداة خارجية (وليس `Cargo.lock` الخاص بنا الذي يضم `0` حزم مسحوبة) | لا يؤثر في منتجنا | لا | التحول لاحقاً إلى `cargo-audit` مثبت من إصدار حديث أو انتظار تحديث `rustsec/audit-check` |
| 4 | `chrono 0.4.46` (`RUSTSEC-2026-0543` — unmaintained) | تبعية مباشرة في المشروع | يخص المشروع | لا ثغرة معروفة حالياً (`0` vulns) | لا | التخطيط للانتقال مستقبلاً إلى `jiff` أو `time` |
| 5 | `rustybuzz 0.14.1` (`RUSTSEC-2026-0206`) و`ttf-parser 0.20.0/0.21.1/0.25.1` (`RUSTSEC-2026-0192`) — unmaintained | تبعيات انتقالية عبر `cosmic-text` | يخص المنظومة الرسومية الخارجية | لا ثغرة معروفة حالياً | لا | متابعة ترقية `cosmic-text` إلى `harfrust`/`swash` الأحدث |
| 6 | `paste 1.0.15` (`RUSTSEC-2024-0436`)، `pin-utils 0.1.1` (`RUSTSEC-2026-0441`)، `serial 0.4.0` (`RUSTSEC-2017-0008`) — unmaintained | تبعيات انتقالية (مثل `portable-pty`) | تبعيات خارجية | لا ثغرة معروفة حالياً | لا | مراجعة التحديثات الدورية لـ`portable-pty` وبقية التبعيات |
| 7 | `pedantic: 1` (`cid-contains-uppercase-letter`) | `appstreamcli validate` | يخص صياغة معرّف المشروع `HTerminalRust` | لا | لا | إبقاء المعرّف متسقاً مع الهوية الحالية وعدم كسره عشوائياً |
| 8 | غياب `VERSIONINFO` داخل `.exe` الخام (موجود في `H-TerminalRustSetup.exe` فقط)، واختلاف عدد أيقونات ARM64 `.deb` (`25` مقابل `45`)، ومحدودية `RPM`/`PKGBUILD`/`Flatpak` كقوالب | تغليف الإصدار | يخص المشروع (تحسينات تغليف ثانوية) | لا | لا | إضافة `winresource` لاحقاً وتوسيع أيقونات ARM64 وبناء القوالب داخل توزيعاتها الأصلية |

## 9. الاختبارات اليدوية غير المنجزة والمخاطر المعروفة

انظر القائمة التنفيذية الكاملة في [`docs/MANUAL_RELEASE_VALIDATION.md`](MANUAL_RELEASE_VALIDATION.md):
- **Windows 10/11 `x64`:** التشغيل التفاعلي، عدم ظهور Console، `ConPTY` مع PowerShell/CMD وإعادة الاتصال، DWM Mica/Acrylic، أيقونة شريط المهام، واختبار `MessageBoxW` الفعلي (**`NOT TESTED`**).
- **Windows `ARM64`:** التشغيل الفعلي على عتاد ARM64 (`NOT TESTED`).
- **Linux Wayland:** جلسة Wayland حقيقية، العربية وIME، HiDPI، والبطاقة الرسومية الحقيقية (**`NOT TESTED`**).
- **Linux X11:** GPU حقيقي، اختصارات لوحة المفاتيح والنسخ/اللصق مع تطبيقات X11 أخرى (**`NOT TESTED`**).
- **قوالب Fedora RPM / Arch PKGBUILD / Flatpak ومثبّت Inno لـARM64:** غير مبنية داخل توزيعاتها الأصلية (**`NOT TESTED`**).

## 10. التوصية النهائية

**لا توجد عيوب برمجية أو أمنية مانعة للـ Draft PR.**
التوصية: **فتح Draft Pull Request** من `migration/rust-native-finalization` إلى `main` لإتاحة مراجعة الكود وتنفيذ الاختبارات اليدوية المذكورة أعلاه، مع **إبقاء الدمج وإنشاء وسم `v3.1.0` معلّقَين حتى موافقة المالك الصريحة بعد اجتياز التحقق البصري على Windows وWayland/GPU حقيقي**.
